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
use std::collections::BTreeMap;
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
    /// For each placed file, the library mod it came from and its SHA-256 then: only what the game
    /// changed or wrote goes back into the library, and only into the mod that placed it.
    #[serde(default)]
    origin: BTreeMap<String, Origin>,
}

#[derive(Serialize, Deserialize, Clone)]
struct Origin {
    id: String,
    sha256: String,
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
    crate::util::write_atomic(p, serde_json::to_string_pretty(v).unwrap().as_bytes()).map_err(|e| format!("guardar el estado de los mods: {e}"))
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

/// A new, empty library folder for a mod: two mods added in the same second get different ones.
fn claim_dir(paths: &Paths, name: &str) -> Res<(String, PathBuf)> {
    fs::create_dir_all(lib_dir(paths)).map_err(err("crear la carpeta del mod"))?;
    let base = new_id(name);
    for n in 1..1000 {
        let id = if n == 1 { base.clone() } else { format!("{base}-{n}") };
        let dir = lib_dir(paths).join(&id);
        match fs::create_dir(&dir) {
            Ok(()) => return Ok((id, dir)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("crear la carpeta del mod: {e}")),
        }
    }
    Err("crear la carpeta del mod: demasiados mods con el mismo nombre".into())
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
    let (id, dir) = claim_dir(paths, &display)?;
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
        return Err("es un menú de trucos: se carga en historia y sandbox, nunca en el online".into());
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

/// The library entry for files found in the port's mods folder that the launcher did not place.
const ADOPTED: &str = "mods-existentes";

fn adopted_name(paths: &Paths) -> &'static str {
    if paths.vodka { "mods que ya estaban en VODKA\\mods" } else { "mods que ya estaban en Larp\\mods" }
}

/// Older versions made a new «mods que ya estaban» entry every time something turned up in mods\
/// (some of them empty): they become one, which keeps the newest copy of each file and is enabled
/// wherever any of them was. Returns that entry, or None when there is none (or it held nothing).
fn merge_adopted(paths: &Paths) -> Res<Option<(String, PathBuf)>> {
    let prefix = format!("{ADOPTED}-");
    let mut ids: Vec<String> = fs::read_dir(lib_dir(paths))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(&prefix))
        .collect();
    // the ids carry the date and time they were made: oldest first, so newer copies win
    ids.sort();
    let Some(keep) = ids.first().cloned() else { return Ok(None) };
    let dir = lib_dir(paths).join(&keep);
    let old: Option<ModInfo> = fs::read_to_string(dir.join("mod.json")).ok().and_then(|t| serde_json::from_str(&t).ok());
    for other in &ids[1..] {
        copy_dir(&lib_dir(paths).join(other), &dir)?;
        for prof in [Profile::Main, Profile::Sandbox, Profile::Coop] {
            if enabled_in(paths, other, prof) {
                set_enabled(paths, &keep, prof, true)?;
            }
        }
        remove(paths, other)?;
    }
    let _ = fs::remove_file(dir.join("mod.json"));
    let source = old.as_ref().map(|o| o.source.clone()).unwrap_or_else(|| mods_folder(paths).to_string_lossy().into_owned());
    let mut info = describe(&dir, &keep, adopted_name(paths), &source)?;
    if info.files.is_empty() {
        remove(paths, &keep)?;
        return Ok(None);
    }
    if let Some(o) = old {
        info.added = o.added;
    }
    write_json(&dir.join("mod.json"), &info)?;
    Ok(Some((keep, dir)))
}

/// Copies anything in <Larp>\mods the launcher did not place into the library, enabled for
/// the main profile (that is where it was running), so the sync never loses a user's file.
/// `written` are files a placed mod wrote while the game ran (already kept in its library copy).
fn adopt_foreign(paths: &Paths, written: &[String]) -> Res<Vec<String>> {
    let folder = mods_folder(paths);
    let active: ActiveFile = read_json(&active_path(paths));
    let mut adopted = vec![];
    let existing = merge_adopted(paths)?;
    let Ok(rd) = fs::read_dir(&folder) else { return Ok(adopted) };
    let foreign: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let n = p.file_name().unwrap().to_string_lossy().to_string();
            // The online mods' launchers put their own client here and take care of it.
            !active.placed.iter().any(|x| x.split('/').next() == Some(n.as_str())) && !written.contains(&n) && !crate::online::is_client_file(&n)
        })
        .collect();
    if foreign.is_empty() {
        return Ok(adopted);
    }
    // Into the one entry for them, not a new one each time something turns up in mods\.
    let (id, dir) = match existing {
        Some(x) => x,
        None => claim_dir(paths, ADOPTED)?,
    };
    for p in &foreign {
        let to = dir.join(p.file_name().unwrap());
        if p.is_dir() { copy_dir(p, &to)?; } else { fs::copy(p, &to).map_err(err("copiar un mod existente"))?; }
    }
    let _ = fs::remove_file(dir.join("mod.json"));
    let info = describe(&dir, &id, adopted_name(paths), &folder.to_string_lossy())?;
    if info.files.is_empty() {
        // only empty folders: nothing to keep, and no empty entry in the list
        remove(paths, &id)?;
        return Ok(adopted);
    }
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

/// Files the game changed or wrote in Larp\mods while it ran (a mod's settings, bookmarks, outfits, logs...)
/// go back into the library copy of the mod that placed them, so they survive the next launch and never stay
/// behind in Larp\mods. A placed file goes back only when its SHA-256 is no longer the one it had when placed:
/// after a store update, the old version's files never overwrite the new one's. New files count when they are
/// inside a placed mod's own folders, or beside its loader at the root (Kerosene.log beside Kerosene.asi).
/// Returns the files that were new, to be taken out together with the placed ones.
fn keep_runtime_files(paths: &Paths, folder: &Path, active: &ActiveFile) -> Res<Vec<String>> {
    let lib = load_library(paths);
    let lists = |rel: &str| lib.iter().find(|m| m.files.iter().any(|f| f.path == rel)).map(|m| m.id.clone());
    // The library mod a placed file belongs to now, and whether that is the mod that placed it (not the
    // new version of a mod updated since).
    let owner_of = |rel: &String| -> Option<(String, bool)> {
        match active.origin.get(rel) {
            Some(o) if lib.iter().any(|m| m.id == o.id) => Some((o.id.clone(), true)),
            Some(_) => lists(rel).map(|id| (id, false)),
            None => lists(rel).map(|id| (id, true)),
        }
    };
    let mut back: Vec<(String, String)> = vec![];
    let mut new_files = vec![];
    // 1. The files placed: back only when the game changed them.
    for rel in &active.placed {
        let live = folder.join(rel);
        if is_script(rel) || !live.is_file() {
            continue;
        }
        match active.origin.get(rel) {
            Some(o) => {
                let Ok(now) = sha256_file(&live) else { continue };
                if now == o.sha256 {
                    continue;
                }
                if lib.iter().any(|m| m.id == o.id) {
                    back.push((o.id.clone(), rel.clone()));
                } else if let Some(m) = lib.iter().find(|m| m.files.iter().any(|f| &f.path == rel && f.sha256 == o.sha256)) {
                    // its mod was updated and the new version ships this file as it was: the change still applies
                    back.push((m.id.clone(), rel.clone()));
                }
            }
            None => {
                // Placed by an Ocaso that kept no hash: back when the game wrote it after the library copy.
                let Some(id) = lists(rel) else { continue };
                let kept = lib_dir(paths).join(&id).join(rel);
                let newer = match (fs::metadata(&live).and_then(|m| m.modified()), fs::metadata(&kept).and_then(|m| m.modified())) {
                    (Ok(a), Ok(b)) => a > b,
                    (Ok(_), Err(_)) => true,
                    _ => false,
                };
                if newer {
                    back.push((id, rel.clone()));
                }
            }
        }
    }
    // 2. New files inside the placed mods' own folders: to the first mod that placed something there.
    let mut tops: Vec<(String, (String, bool))> = vec![];
    for rel in &active.placed {
        let Some((top, _)) = rel.split_once('/') else { continue };
        if tops.iter().any(|(t, _)| t == top) {
            continue;
        }
        if let Some(owner) = owner_of(rel) {
            tops.push((top.to_string(), owner));
        }
    }
    for (top, (id, placed_it)) in &tops {
        let mut rel = vec![];
        list_files(folder, &folder.join(top), &mut rel);
        for r in rel {
            let key = r.to_string_lossy().replace('\\', "/");
            if active.placed.contains(&key) {
                continue;
            }
            // a script is taken out with the rest and never kept
            new_files.push(key.clone());
            if is_script(&key) || (!placed_it && lib_dir(paths).join(id).join(&r).exists()) {
                continue;
            }
            back.push((id.clone(), key));
        }
    }
    // 3. New files at the root (not mods: a .dll or .asi there is the player's, adopted as before): to the
    //    mod whose root file has the same start of name, or to the only mod placed.
    let mut owners: Vec<(String, bool)> = vec![];
    let mut stems: Vec<(String, (String, bool))> = vec![];
    for rel in &active.placed {
        let Some(owner) = owner_of(rel) else { continue };
        if !rel.contains('/') {
            let stem = Path::new(rel).file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
            if !stem.is_empty() {
                stems.push((stem, owner.clone()));
            }
        }
        if !owners.iter().any(|(id, _)| *id == owner.0) {
            owners.push(owner);
        }
    }
    for e in fs::read_dir(folder).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if !e.path().is_file() || active.placed.contains(&n) || is_loadable(&n) || is_script(&n) || crate::online::is_client_file(&n) {
            continue;
        }
        let stem = Path::new(&n).file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
        let by_name = stems.iter().filter(|(s, _)| stem.starts_with(s.as_str())).max_by_key(|(s, _)| s.len()).map(|(_, o)| o.clone());
        let Some((id, placed_it)) = by_name.or_else(|| (owners.len() == 1).then(|| owners[0].clone())) else { continue };
        new_files.push(n.clone());
        if !placed_it && lib_dir(paths).join(&id).join(&n).exists() {
            continue;
        }
        back.push((id, n));
    }
    // Copy them, then describe again the mods that changed.
    let mut changed: Vec<String> = vec![];
    for (id, rel) in back {
        let live = folder.join(&rel);
        let kept = lib_dir(paths).join(&id).join(&rel);
        // a file Windows will not let us read (blocked by an antivirus): nothing to keep
        let Ok(now) = sha256_file(&live) else { continue };
        if kept.is_file() && sha256_file(&kept).ok().as_deref() == Some(now.as_str()) {
            continue;
        }
        if let Some(parent) = kept.parent() {
            fs::create_dir_all(parent).map_err(err("guardar los ajustes del mod"))?;
        }
        fs::copy(&live, &kept).map_err(err("guardar los ajustes del mod"))?;
        if !changed.contains(&id) {
            changed.push(id);
        }
    }
    for id in changed {
        let Some(info) = lib.iter().find(|m| m.id == id) else { continue };
        let src = lib_dir(paths).join(&id);
        let mut fresh = describe(&src, &info.id, &info.name, &info.source)?;
        fresh.added = info.added.clone();
        write_json(&src.join("mod.json"), &fresh)?;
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
    let folder = mods_folder(paths);
    // 1. keep what the placed mods changed or wrote (before adopting anything, so a file the game wrote
    //    is not taken for one of the player's), then take out what we placed (and what they wrote)
    let before: ActiveFile = read_json(&active_path(paths));
    let written = keep_runtime_files(paths, &folder, &before)?;
    adopt_foreign(paths, &written)?;
    let mut active: ActiveFile = read_json(&active_path(paths));
    // A file that cannot be taken out now (an antivirus holds it) stays listed and is tried
    // again next time, instead of stopping the game from starting.
    let mut stuck = vec![];
    for rel in active.placed.drain(..).chain(written) {
        let p = folder.join(&rel);
        if p.is_file() && fs::remove_file(&p).is_err() {
            stuck.push(rel);
        }
    }
    active.origin.retain(|k, _| stuck.contains(k));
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
    let mut plan: Vec<(PathBuf, String, Origin)> = vec![];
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
            plan.push((from, f.path.clone(), Origin { id: info.id.clone(), sha256: f.sha256.clone() }));
        }
        if !loaded.contains(&info.name) {
            loaded.push(info.name.clone());
        }
    }
    let mut result = Ok(());
    for (from, rel, origin) in plan {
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
        active.origin.insert(rel.clone(), origin);
        active.placed.push(rel);
    }
    // Recorded even after a failure, so the next launch takes out exactly what was put in.
    active.profile = profile.map(|p| p.key()).unwrap_or("seguro").into();
    write_json(&active_path(paths), &active)?;
    result?;
    Ok(loaded)
}

/// The names of the library's mods enabled in a profile.
pub fn enabled_names(paths: &Paths, profile: Profile) -> Vec<String> {
    let lib = load_library(paths);
    lib.iter().filter(|m| enabled_in(paths, &m.id, profile)).map(|m| m.name.clone()).collect()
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
        crate::util::TEST_IGNORE_RUNNING_GAME.store(true, std::sync::atomic::Ordering::SeqCst);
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

    fn fake_larp(name: &str) -> (PathBuf, Paths) {
        crate::util::TEST_IGNORE_RUNNING_GAME.store(true, std::sync::atomic::Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!("ocaso-mods-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::create_dir_all(root.join("data")).unwrap();
        fs::write(root.join("bin").join("larp.exe"), b"MZ").unwrap();
        let paths = Paths::new(&root.to_string_lossy()).unwrap();
        (root, paths)
    }

    /// A library mod made of (path, content) pairs, enabled in historia.
    fn lib_mod(paths: &Paths, id: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let dir = lib_dir(paths).join(id);
        for (p, b) in files {
            let f = dir.join(p);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(f, b).unwrap();
        }
        let info = describe(&dir, id, id, "prueba").unwrap();
        write_json(&dir.join("mod.json"), &info).unwrap();
        set_enabled(paths, id, Profile::Main, true).unwrap();
        dir
    }

    /// A store update replaces v1 by v2 between two games: the next launch keeps v2 as it is (no v1
    /// file over it, nothing v2 dropped comes back), and a setting the player changed still applies.
    #[test]
    fn an_updated_mod_never_gets_the_old_files_back() {
        let (root, paths) = fake_larp("update");
        lib_mod(&paths, "foo-v1", &[("Foo.asi", b"asi 1"), ("Foo/data.dll", b"dll 1"), ("Foo/old.dll", b"old"), ("Foo/settings.ini", b"a=1")]);
        sync(&paths, Profile::Main).unwrap();
        let live = mods_folder(&paths);
        // the game ran and the player changed a setting
        fs::write(live.join("Foo").join("settings.ini"), b"a=2").unwrap();
        // the store: v2 comes in as a new library mod, v1 goes
        let v2 = lib_mod(&paths, "foo-v2", &[("Foo.asi", b"asi 2"), ("Foo/data.dll", b"dll 2"), ("Foo/settings.ini", b"a=1")]);
        remove(&paths, "foo-v1").unwrap();
        sync(&paths, Profile::Main).unwrap();
        assert_eq!(fs::read(v2.join("Foo").join("data.dll")).unwrap(), b"dll 2");
        assert!(!v2.join("Foo").join("old.dll").exists(), "what v2 dropped stays out");
        assert_eq!(fs::read(v2.join("Foo").join("settings.ini")).unwrap(), b"a=2", "the player's setting is kept");
        assert_eq!(fs::read(live.join("Foo").join("data.dll")).unwrap(), b"dll 2");
        assert!(!live.join("Foo").join("old.dll").exists());
        // a file v2 changed, which the game also touched under v1: v2's stays
        let (root2, paths2) = fake_larp("update2");
        lib_mod(&paths2, "bar-v1", &[("Bar.asi", b"asi 1"), ("Bar/settings.ini", b"a=1")]);
        sync(&paths2, Profile::Main).unwrap();
        fs::write(mods_folder(&paths2).join("Bar").join("settings.ini"), b"a=2").unwrap();
        let b2 = lib_mod(&paths2, "bar-v2", &[("Bar.asi", b"asi 2"), ("Bar/settings.ini", b"a=1\nb=1")]);
        remove(&paths2, "bar-v1").unwrap();
        sync(&paths2, Profile::Main).unwrap();
        assert_eq!(fs::read(b2.join("Bar").join("settings.ini")).unwrap(), b"a=1\nb=1");
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&root2);
    }

    /// A setting changed beside the loader at the root and a log the mod wrote there are kept with the
    /// mod, not lost nor adopted as «mods que ya estaban».
    #[test]
    fn root_files_the_game_writes_stay_with_their_mod() {
        let (root, paths) = fake_larp("root");
        let dir = lib_mod(&paths, "bar", &[("Bar.asi", b"asi"), ("Bar.ini", b"x=1")]);
        let other = lib_mod(&paths, "baz", &[("Baz.asi", b"asi")]);
        sync(&paths, Profile::Main).unwrap();
        let live = mods_folder(&paths);
        fs::write(live.join("Bar.ini"), b"x=2").unwrap();
        fs::write(live.join("Bar.log"), b"log").unwrap();
        sync_none(&paths).unwrap();
        assert_eq!(fs::read(dir.join("Bar.ini")).unwrap(), b"x=2");
        assert!(dir.join("Bar.log").is_file() && !other.join("Bar.log").exists());
        assert_eq!(load_library(&paths).len(), 2, "nothing adopted");
        let mut left = vec![];
        list_files(&live, &live, &mut left);
        assert!(left.is_empty(), "{left:?}");
        // a mod the player drops in by hand is still adopted
        fs::write(live.join("Mine.asi"), b"mine").unwrap();
        sync(&paths, Profile::Main).unwrap();
        assert_eq!(load_library(&paths).len(), 3);
        let _ = fs::remove_dir_all(&root);
    }

    /// The «mods que ya estaban» entries older versions made again and again become one (empty ones
    /// go), and what turns up later in mods\\ joins it instead of making another.
    #[test]
    fn found_mods_go_into_one_entry() {
        let (root, paths) = fake_larp("adopted");
        let a = lib_mod(&paths, "mods-existentes-20261211-215656", &[("Old.asi", b"old"), ("Old.log", b"1")]);
        lib_mod(&paths, "mods-existentes-20261212-210029", &[]);
        lib_mod(&paths, "mods-existentes-20261212-224527", &[("Old.log", b"2"), ("Cam.ini", b"x")]);
        set_enabled(&paths, "mods-existentes-20261212-224527", Profile::Sandbox, true).unwrap();
        let loaded = sync(&paths, Profile::Main).unwrap();
        let lib = load_library(&paths);
        assert_eq!(lib.len(), 1, "{:?}", lib.iter().map(|m| &m.id).collect::<Vec<_>>());
        assert_eq!(lib[0].id, "mods-existentes-20261211-215656");
        assert_eq!(lib[0].name, "mods que ya estaban en Larp\\mods");
        assert_eq!(fs::read(a.join("Old.log")).unwrap(), b"2", "the newest copy wins");
        assert!(a.join("Cam.ini").is_file());
        assert!(enabled_in(&paths, &lib[0].id, Profile::Sandbox));
        assert_eq!(loaded, vec!["mods que ya estaban en Larp\\mods".to_string()]);
        fs::write(mods_folder(&paths).join("Mine.asi"), b"mine").unwrap();
        sync(&paths, Profile::Main).unwrap();
        let lib = load_library(&paths);
        assert_eq!(lib.len(), 1);
        assert!(lib[0].files.iter().any(|f| f.path == "Mine.asi"));
        // only empty entries: none left
        let (root2, paths2) = fake_larp("adopted-empty");
        lib_mod(&paths2, "mods-existentes-20261212-230702", &[]);
        sync(&paths2, Profile::Main).unwrap();
        assert!(load_library(&paths2).is_empty());
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&root2);
    }

    /// Two mods that share a folder: neither takes the other's files, and a new file goes to one only.
    #[test]
    fn mods_sharing_a_folder_keep_their_own_files() {
        let (root, paths) = fake_larp("shared");
        let a = lib_mod(&paths, "a", &[("A.asi", b"a"), ("Shared/a.txt", b"a")]);
        let b = lib_mod(&paths, "b", &[("B.asi", b"b"), ("Shared/b.txt", b"b")]);
        sync(&paths, Profile::Main).unwrap();
        let live = mods_folder(&paths);
        fs::write(live.join("Shared").join("b.txt"), b"b2").unwrap();
        fs::write(live.join("Shared").join("new.txt"), b"n").unwrap();
        sync_none(&paths).unwrap();
        assert!(!a.join("Shared").join("b.txt").exists() && !b.join("Shared").join("a.txt").exists());
        assert_eq!(fs::read(b.join("Shared").join("b.txt")).unwrap(), b"b2");
        assert!(a.join("Shared").join("new.txt").is_file() != b.join("Shared").join("new.txt").is_file());
        let _ = fs::remove_dir_all(&root);
    }

    /// Two mods with the same name added in the same second get their own folders.
    #[test]
    fn two_mods_added_at_once_do_not_collide() {
        let (root, paths) = fake_larp("ids");
        let src = root.join("src");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("X.asi"), b"x").unwrap();
        let one = add(&paths, vec![src.to_string_lossy().into_owned()], Some("X".into())).unwrap();
        let two = add(&paths, vec![src.to_string_lossy().into_owned()], Some("X".into())).unwrap();
        assert_ne!(one.id, two.id);
        assert!(library_dir(&paths, &one.id).join("X.asi").is_file() && library_dir(&paths, &two.id).join("X.asi").is_file());
        let _ = fs::remove_dir_all(&root);
    }
}
