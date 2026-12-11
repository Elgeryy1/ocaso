//! Mod manager. LarpCity loads every .dll and .asi in <Larp>\mods (also <bin>\mods and
//! %LOCALAPPDATA%\larp\mods), sorted by name; LARP_NO_MODS=1 turns that off.
//!
//! The launcher keeps each mod as a copy in <Larp>\enhanced\mods\<id>, remembers which
//! mods each profile (historia / sandbox) uses, and right before a launch puts exactly that
//! profile's mods into <Larp>\mods. It only ever removes files it placed there itself;
//! anything else found in <Larp>\mods is first copied into the library.
//! Mods are added only from files the user picks: the launcher downloads nothing.

use crate::util::{copy_dir, err, stamp, Paths, Profile, Res};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone)]
pub struct ModFile {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ModInfo {
    pub id: String,
    pub name: String,
    pub added: String,
    pub source: String,
    pub files: Vec<ModFile>,
    pub loadable: Vec<String>,
}

#[derive(Serialize, Deserialize, Default)]
struct ProfilesFile {
    main: Vec<String>,
    sandbox: Vec<String>,
    #[serde(default)]
    coop: Vec<String>,
}

#[derive(Serialize, Deserialize, Default)]
struct ActiveFile {
    profile: String,
    placed: Vec<String>,
}

#[derive(Serialize)]
pub struct ModsState {
    pub library: Vec<ModEntry>,
    pub other_locations: Vec<OtherLocation>,
    pub mods_folder: String,
}

#[derive(Serialize)]
pub struct ModEntry {
    pub info: ModInfo,
    pub main: bool,
    pub sandbox: bool,
    pub coop: bool,
}

#[derive(Serialize)]
pub struct OtherLocation {
    pub path: String,
    pub files: Vec<String>,
    pub note: String,
}

fn lib_dir(paths: &Paths) -> PathBuf {
    paths.enhanced().join("mods")
}
fn mods_folder(paths: &Paths) -> PathBuf {
    paths.root.join("mods")
}
fn profiles_path(paths: &Paths) -> PathBuf {
    paths.enhanced().join("mod-profiles.json")
}
fn active_path(paths: &Paths) -> PathBuf {
    paths.enhanced().join("mods-active.json")
}

fn read_json<T: for<'a> Deserialize<'a> + Default>(p: &Path) -> T {
    fs::read_to_string(p).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}
fn write_json<T: Serialize>(p: &Path, v: &T) -> Res<()> {
    if let Some(d) = p.parent() {
        fs::create_dir_all(d).map_err(err("crear enhanced"))?;
    }
    fs::write(p, serde_json::to_string_pretty(v).unwrap()).map_err(err("guardar el estado de los mods"))
}

fn sha256_file(p: &Path) -> Res<String> {
    let bytes = fs::read(p).map_err(err("leer un archivo del mod"))?;
    let mut h = Sha256::new();
    h.update(&bytes);
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn list_files(base: &Path, dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                list_files(base, &p, out);
            } else {
                out.push(p.strip_prefix(base).unwrap().to_path_buf());
            }
        }
    }
}

/// Installer and updater scripts some mods ship (Kerosene's update.bat): the game never runs them,
/// Ocaso updates mods itself, and antivirus programs often block them, so they never go into Larp\mods.
pub fn is_script(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    [".bat", ".cmd", ".ps1", ".vbs"].iter().any(|x| l.ends_with(x))
}

fn is_loadable(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    l.ends_with(".dll") || l.ends_with(".asi")
}

fn describe(dir: &Path, id: &str, name: &str, source: &str) -> Res<ModInfo> {
    let mut rel = vec![];
    list_files(dir, dir, &mut rel);
    rel.sort();
    let mut files = vec![];
    for r in &rel {
        if r.file_name().map(|n| n == "mod.json").unwrap_or(false) && r.parent().map(|p| p.as_os_str().is_empty()).unwrap_or(true) {
            continue;
        }
        let full = dir.join(r);
        // a file Windows will not let us read (an antivirus blocked it) is left out, not fatal
        let Ok(sha256) = sha256_file(&full) else { continue };
        files.push(ModFile {
            path: r.to_string_lossy().replace('\\', "/"),
            size: fs::metadata(&full).map(|m| m.len()).unwrap_or(0),
            sha256,
        });
    }
    let loadable = files.iter().filter(|f| !f.path.contains('/') && is_loadable(&f.path)).map(|f| f.path.clone()).collect();
    Ok(ModInfo {
        id: id.into(),
        name: name.into(),
        added: chrono::Local::now().format("%d/%m/%Y %H:%M").to_string(),
        source: source.into(),
        files,
        loadable,
    })
}

fn load_library(paths: &Paths) -> Vec<ModInfo> {
    let mut out: Vec<ModInfo> = fs::read_dir(lib_dir(paths))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| fs::read_to_string(e.path().join("mod.json")).ok())
        .filter_map(|s| serde_json::from_str(&s).ok())
        .collect();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

fn new_id(name: &str) -> String {
    let slug: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    format!("{}-{}", if slug.is_empty() { "mod".into() } else { slug }, stamp())
}

/// Adds a mod from a folder (its whole content) or from single files.
pub fn add(paths: &Paths, sources: Vec<String>, name: Option<String>) -> Res<ModInfo> {
    if sources.is_empty() {
        return Err("no has elegido ningún archivo".into());
    }
    let first = PathBuf::from(&sources[0]);
    let display = name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| {
        first.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "mod".into())
    });
    let id = new_id(&display);
    let dir = lib_dir(paths).join(&id);
    fs::create_dir_all(&dir).map_err(err("crear la carpeta del mod"))?;
    let result = (|| -> Res<ModInfo> {
        if sources.len() == 1 && first.is_dir() {
            copy_dir(&first, &dir)?;
        } else {
            for s in &sources {
                let p = PathBuf::from(s);
                if p.is_dir() {
                    copy_dir(&p, &dir.join(p.file_name().unwrap()))?;
                } else {
                    fs::copy(&p, dir.join(p.file_name().unwrap())).map_err(err("copiar el archivo del mod"))?;
                }
            }
        }
        let info = describe(&dir, &id, &display, &sources.join("; "))?;
        if info.loadable.is_empty() {
            return Err("no hay ningún .dll ni .asi en la raíz: LarpCity no cargaría nada de esto".into());
        }
        write_json(&dir.join("mod.json"), &info)?;
        Ok(info)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&dir);
    }
    result
}

pub fn remove(paths: &Paths, id: &str) -> Res<()> {
    crate::util::ensure_not_running("quitar un mod")?;
    if id.contains(['/', '\\']) || id.contains("..") {
        return Err("mod no válido".into());
    }
    set_enabled(paths, id, Profile::Main, false)?;
    set_enabled(paths, id, Profile::Sandbox, false)?;
    set_enabled(paths, id, Profile::Coop, false)?;
    let dir = lib_dir(paths).join(id);
    if dir.is_dir() {
        fs::remove_dir_all(&dir).map_err(err("borrar la copia del mod"))?;
    }
    Ok(())
}

/// Where the library keeps a mod's copy.
pub fn library_dir(paths: &Paths, id: &str) -> PathBuf {
    lib_dir(paths).join(id)
}

/// Says where a mod came from (the store writes its page and version).
pub fn set_source(paths: &Paths, id: &str, source: &str) -> Res<()> {
    let p = lib_dir(paths).join(id).join("mod.json");
    let mut info: ModInfo = serde_json::from_str(&fs::read_to_string(&p).map_err(err("leer el mod"))?).map_err(err("leer el mod"))?;
    info.source = source.to_string();
    write_json(&p, &info)
}

pub fn enabled_in(paths: &Paths, id: &str, profile: Profile) -> bool {
    let pf: ProfilesFile = read_json(&profiles_path(paths));
    match profile {
        Profile::Main => &pf.main,
        Profile::Sandbox => &pf.sandbox,
        Profile::Coop => &pf.coop,
    }
    .iter()
    .any(|x| x == id)
}

pub fn set_enabled(paths: &Paths, id: &str, profile: Profile, on: bool) -> Res<()> {
    if on && profile == Profile::Coop && crate::tienda::trainer_library_ids(paths).iter().any(|x| x == id) {
        return Err("es un menú de trucos: se carga en historia y sandbox, nunca en co-op".into());
    }
    let mut pf: ProfilesFile = read_json(&profiles_path(paths));
    let list = match profile {
        Profile::Main => &mut pf.main,
        Profile::Sandbox => &mut pf.sandbox,
        Profile::Coop => &mut pf.coop,
    };
    list.retain(|x| x != id);
    if on {
        list.push(id.to_string());
    }
    write_json(&profiles_path(paths), &pf)
}

/// Copies anything in <Larp>\mods the launcher did not place into the library, enabled for
/// the main profile (that is where it was running), so the sync never loses a user's file.
fn adopt_foreign(paths: &Paths) -> Res<Vec<String>> {
    let folder = mods_folder(paths);
    let active: ActiveFile = read_json(&active_path(paths));
    let mut adopted = vec![];
    let Ok(rd) = fs::read_dir(&folder) else { return Ok(adopted) };
    let foreign: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let n = p.file_name().unwrap().to_string_lossy().to_string();
            !active.placed.iter().any(|x| x.split('/').next() == Some(n.as_str()))
        })
        .collect();
    if foreign.is_empty() {
        return Ok(adopted);
    }
    let id = new_id("mods-existentes");
    let dir = lib_dir(paths).join(&id);
    fs::create_dir_all(&dir).map_err(err("crear la carpeta del mod"))?;
    for p in &foreign {
        let to = dir.join(p.file_name().unwrap());
        if p.is_dir() { copy_dir(p, &to)?; } else { fs::copy(p, &to).map_err(err("copiar un mod existente"))?; }
    }
    let info = describe(&dir, &id, "mods que ya estaban en Larp\\mods", &folder.to_string_lossy())?;
    write_json(&dir.join("mod.json"), &info)?;
    set_enabled(paths, &id, Profile::Main, true)?;
    // The originals are now both in the library and in mods\: mark them as placed by us.
    let mut active = active;
    for p in &foreign {
        let mut rel = vec![];
        if p.is_dir() {
            list_files(&folder, p, &mut rel);
        } else {
            rel.push(p.strip_prefix(&folder).unwrap().to_path_buf());
        }
        for r in rel {
            active.placed.push(r.to_string_lossy().replace('\\', "/"));
        }
    }
    write_json(&active_path(paths), &active)?;
    adopted.push(id);
    Ok(adopted)
}

/// Files a placed mod wrote or changed inside its own folders while the game ran (its settings, bookmarks,
/// outfits...) go back into the library copy, so they survive the next launch and never stay behind in
/// Larp\mods. Returns the files that were new, to be taken out together with the placed ones.
fn keep_runtime_files(paths: &Paths, folder: &Path, placed: &[String]) -> Res<Vec<String>> {
    let mut new_files = vec![];
    for info in load_library(paths) {
        if !info.files.iter().any(|f| placed.contains(&f.path)) {
            continue;
        }
        let mut tops: Vec<String> = info.files.iter().filter_map(|f| f.path.split_once('/').map(|(a, _)| a.to_string())).collect();
        tops.sort();
        tops.dedup();
        let src = lib_dir(paths).join(&info.id);
        let mut changed = false;
        for top in tops {
            let mut rel = vec![];
            list_files(folder, &folder.join(&top), &mut rel);
            for r in rel {
                let key = r.to_string_lossy().replace('\\', "/");
                let live = folder.join(&r);
                let kept = src.join(&r);
                // a script, or a file Windows will not let us read (blocked by an antivirus):
                // nothing to keep; it is still taken out with the rest
                let Ok(now) = sha256_file(&live) else {
                    if !placed.contains(&key) {
                        new_files.push(key);
                    }
                    continue;
                };
                if is_script(&key) {
                    if !placed.contains(&key) {
                        new_files.push(key);
                    }
                    continue;
                }
                if !kept.is_file() || sha256_file(&kept).ok().as_deref() != Some(now.as_str()) {
                    if let Some(parent) = kept.parent() {
                        fs::create_dir_all(parent).map_err(err("guardar los ajustes del mod"))?;
                    }
                    fs::copy(&live, &kept).map_err(err("guardar los ajustes del mod"))?;
                    changed = true;
                }
                if !placed.contains(&key) {
                    new_files.push(key);
                }
            }
        }
        if changed {
            let mut fresh = describe(&src, &info.id, &info.name, &info.source)?;
            fresh.added = info.added.clone();
            write_json(&src.join("mod.json"), &fresh)?;
        }
    }
    Ok(new_files)
}

/// Puts exactly the profile's enabled mods into <Larp>\mods. Called before each launch.
pub fn sync(paths: &Paths, profile: Profile) -> Res<Vec<String>> {
    place(paths, Some(profile))
}

/// Safe mode: <Larp>\mods left empty for one game. What is enabled does not change.
pub fn sync_none(paths: &Paths) -> Res<Vec<String>> {
    place(paths, None)
}

fn place(paths: &Paths, profile: Option<Profile>) -> Res<Vec<String>> {
    crate::util::ensure_not_running("cambiar los mods")?;
    adopt_foreign(paths)?;
    let folder = mods_folder(paths);
    let mut active: ActiveFile = read_json(&active_path(paths));
    // 1. keep what the placed mods wrote, then take out what we placed (and what they wrote)
    let written = keep_runtime_files(paths, &folder, &active.placed)?;
    // A file that cannot be taken out now (an antivirus holds it) stays listed and is tried
    // again next time, instead of stopping the game from starting.
    let mut stuck = vec![];
    for rel in active.placed.drain(..).chain(written) {
        let p = folder.join(&rel);
        if p.is_file() && fs::remove_file(&p).is_err() {
            stuck.push(rel);
        }
    }
    active.placed = stuck;
    remove_empty_dirs(&folder);
    // 2. place the profile's mods
    let pf: ProfilesFile = read_json(&profiles_path(paths));
    let ids = match profile {
        Some(Profile::Main) => pf.main,
        Some(Profile::Sandbox) => pf.sandbox,
        Some(Profile::Coop) => pf.coop,
        None => vec![],
    };
    let lib = load_library(paths);
    // Check everything first, so a broken library entry never leaves half a mod in Larp\mods.
    let mut plan: Vec<(PathBuf, String)> = vec![];
    let mut loaded = vec![];
    for id in ids {
        let Some(info) = lib.iter().find(|m| m.id == id) else { continue };
        let src = lib_dir(paths).join(&info.id);
        for f in &info.files {
            if is_script(&f.path) {
                continue; // installer and updater scripts stay in the library only
            }
            let from = src.join(&f.path);
            if !from.is_file() {
                if info.loadable.contains(&f.path) {
                    return Err(format!("al mod «{}» le falta {} en la biblioteca: vuelve a añadirlo", info.name, f.path));
                }
                continue; // a file the mod wrote and later removed: nothing to place
            }
            plan.push((from, f.path.clone()));
        }
        loaded.push(info.name.clone());
    }
    let mut result = Ok(());
    for (from, rel) in plan {
        let to = folder.join(&rel);
        let step = to
            .parent()
            .map(|p| fs::create_dir_all(p).map_err(err("crear Larp\\mods")))
            .unwrap_or(Ok(()))
            .and_then(|_| fs::copy(&from, &to).map(|_| ()).map_err(err("colocar un mod")));
        if let Err(e) = step {
            result = Err(e);
            break;
        }
        active.placed.push(rel);
    }
    // Recorded even after a failure, so the next launch takes out exactly what was put in.
    active.profile = profile.map(|p| p.key()).unwrap_or("seguro").into();
    write_json(&active_path(paths), &active)?;
    result?;
    Ok(loaded)
}

/// Adds files something else put in Larp\mods for this session (the co-op mod), so the next
/// sync takes them out like any placed mod file.
pub fn record_placed(paths: &Paths, rels: &[String]) -> Res<()> {
    let mut active: ActiveFile = read_json(&active_path(paths));
    for r in rels {
        if !active.placed.contains(r) {
            active.placed.push(r.clone());
        }
    }
    write_json(&active_path(paths), &active)
}

fn remove_empty_dirs(dir: &Path) {
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                remove_empty_dirs(&p);
                let _ = fs::remove_dir(&p); // only succeeds when empty
            }
        }
    }
}

pub fn state(paths: &Paths) -> ModsState {
    let pf: ProfilesFile = read_json(&profiles_path(paths));
    let library = load_library(paths)
        .into_iter()
        .map(|info| ModEntry {
            main: pf.main.contains(&info.id),
            sandbox: pf.sandbox.contains(&info.id),
            coop: pf.coop.contains(&info.id),
            info,
        })
        .collect();
    let mut other_locations = vec![];
    let mut check = |p: PathBuf, note: &str| {
        let mut files = vec![];
        if let Ok(rd) = fs::read_dir(&p) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if is_loadable(&n) {
                    files.push(n);
                }
            }
        }
        if !files.is_empty() {
            other_locations.push(OtherLocation { path: p.to_string_lossy().into_owned(), files, note: note.into() });
        }
    };
    check(paths.root.join("bin").join("mods"), "LarpCity carga esta carpeta en los dos perfiles");
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        check(PathBuf::from(local).join("larp").join("mods"), "LarpCity carga esta carpeta en los dos perfiles");
    }
    check(paths.root.join("mfg"), "MFG Unlocker: LarpCity lo busca aquí");
    let winmm = paths.root.join("bin").join("winmm.dll");
    if winmm.is_file() {
        other_locations.push(OtherLocation {
            path: paths.root.join("bin").to_string_lossy().into_owned(),
            files: vec!["winmm.dll".into()],
            note: "un proxy winmm.dll junto a larp.exe se carga siempre".into(),
        });
    }
    ModsState { library, other_locations, mods_folder: mods_folder(paths).to_string_lossy().into_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mod that ships an updater script (Kerosene's update.bat): the game gets the mod, never
    /// the script, and a sync after a game still works and takes everything out.
    #[test]
    fn scripts_stay_in_the_library() {
        let root = std::env::temp_dir().join(format!("ocaso-scripts-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::create_dir_all(root.join("data")).unwrap();
        fs::write(root.join("bin").join("larp.exe"), b"MZ").unwrap();
        let paths = Paths::new(&root.to_string_lossy()).unwrap();
        let dir = lib_dir(&paths).join("kero");
        fs::create_dir_all(dir.join("Kerosene")).unwrap();
        fs::write(dir.join("Kerosene.asi"), b"asi").unwrap();
        fs::write(dir.join("Kerosene").join("settings.ini"), b"a=1").unwrap();
        fs::write(dir.join("Kerosene").join("update.bat"), b"@echo off").unwrap();
        let info = describe(&dir, "kero", "Kerosene", "prueba").unwrap();
        write_json(&dir.join("mod.json"), &info).unwrap();
        set_enabled(&paths, "kero", Profile::Main, true).unwrap();

        sync(&paths, Profile::Main).unwrap();
        let live = mods_folder(&paths);
        assert!(live.join("Kerosene.asi").is_file() && live.join("Kerosene").join("settings.ini").is_file());
        assert!(!live.join("Kerosene").join("update.bat").exists());
        assert!(dir.join("Kerosene").join("update.bat").is_file(), "the library keeps it");

        // the game ran: the mod changed its settings and an updater wrote a script beside them
        fs::write(live.join("Kerosene").join("settings.ini"), b"a=2").unwrap();
        fs::write(live.join("Kerosene").join("other.cmd"), b"@echo off").unwrap();
        sync_none(&paths).unwrap();
        assert_eq!(fs::read(dir.join("Kerosene").join("settings.ini")).unwrap(), b"a=2");
        assert!(!dir.join("Kerosene").join("other.cmd").exists());
        let mut left = vec![];
        list_files(&live, &live, &mut left);
        assert!(left.is_empty(), "{left:?}");
        let _ = fs::remove_dir_all(&root);
    }
}
