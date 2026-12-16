//! Save slots and their backups. Saves are only ever read, zipped and (on an explicit
//! restore) replaced as a whole after the current ones were zipped first. Nothing here
//! deletes a save without a zip of it existing beside the backups.

use crate::util::{copy_dir, ensure_not_running, err, rotate, stamp, Paths, Profile, Res, TITLE_ID};
use serde::Serialize;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[derive(Serialize)]
pub struct Slot {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub version: String,
    pub size: u64,
    pub modified: String,
    pub modified_ts: i64,
}

#[derive(Serialize)]
pub struct Backup {
    pub file: String,
    pub name: String,
    pub size: u64,
    pub created: String,
    pub auto: bool,
    pub label: String,
}

fn fmt_time(t: std::time::SystemTime) -> (String, i64) {
    let dt: chrono::DateTime<chrono::Local> = t.into();
    (dt.format("%d/%m/%Y %H:%M").to_string(), dt.timestamp())
}

/// The ASAV header keeps the slot's display name as UTF-16 at 0x28 (0x100 bytes).
fn slot_title(file: &Path) -> String {
    let mut buf = [0u8; 0x128];
    if let Ok(mut f) = File::open(file) {
        if f.read_exact(&mut buf).is_ok() && &buf[0..4] == b"ASAV" {
            let u: Vec<u16> = buf[0x28..0x128].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            let end = u.iter().position(|&x| x == 0).unwrap_or(u.len());
            return String::from_utf16_lossy(&u[..end]);
        }
    }
    String::new()
}

pub fn list_slots(paths: &Paths, profile: Profile) -> Vec<Slot> {
    let mut out = vec![];
    walk_slots(&paths.saves_dir(profile), &mut out);
    out.sort_by(|a, b| b.modified_ts.cmp(&a.modified_ts));
    out
}

fn walk_slots(dir: &Path, out: &mut Vec<Slot>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        let name = e.file_name().to_string_lossy().into_owned();
        if let Some((slot, _)) = name.split_once('~') {
            // <Slot~hash>\v<N>\0 : the newest version folder holds the live data.
            let mut versions: Vec<(u32, PathBuf)> = fs::read_dir(&p)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|v| {
                    let n = v.file_name().to_string_lossy().into_owned();
                    n.strip_prefix('v').and_then(|x| x.parse::<u32>().ok()).map(|x| (x, v.path()))
                })
                .collect();
            versions.sort();
            if let Some((ver, vp)) = versions.last() {
                let data = vp.join("0");
                let meta = fs::metadata(&data).ok();
                let (modified, ts) = meta.as_ref().and_then(|m| m.modified().ok()).map(fmt_time).unwrap_or_default();
                let kind = if slot.starts_with("SARC") {
                    "partida"
                } else if slot.starts_with("Settings") {
                    "ajustes"
                } else if slot == "Player" {
                    "perfil"
                } else {
                    "otro"
                };
                out.push(Slot {
                    id: slot.to_string(),
                    kind: kind.into(),
                    name: slot_title(&data),
                    version: format!("v{ver}"),
                    size: meta.map(|m| m.len()).unwrap_or(0),
                    modified,
                    modified_ts: ts,
                });
            }
        } else {
            walk_slots(&p, out);
        }
    }
}

fn backup_dir(paths: &Paths, profile: Profile) -> PathBuf {
    paths.backups().join(format!("saves-{}", profile.key()))
}

fn zip_dir(src: &Path, dest: &Path) -> Res<u64> {
    let f = File::create(dest).map_err(err("crear la copia"))?;
    let mut z = zip::ZipWriter::new(f);
    let opts: zip::write::SimpleFileOptions =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut n = 0;
    fn add(z: &mut zip::ZipWriter<File>, base: &Path, dir: &Path, opts: zip::write::SimpleFileOptions, n: &mut u64) -> Res<()> {
        for e in fs::read_dir(dir).map_err(err("leer partidas"))?.flatten() {
            let p = e.path();
            let rel = p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
            if p.is_dir() {
                z.add_directory(format!("{rel}/"), opts).map_err(err("comprimir"))?;
                add(z, base, &p, opts, n)?;
            } else {
                z.start_file(rel, opts).map_err(err("comprimir"))?;
                let bytes = fs::read(&p).map_err(err("leer una partida"))?;
                z.write_all(&bytes).map_err(err("comprimir"))?;
                *n += 1;
            }
        }
        Ok(())
    }
    add(&mut z, src, src, opts, &mut n)?;
    z.finish().map_err(err("cerrar la copia"))?;
    Ok(n)
}

/// Zips the profile's saves folder. `auto` copies rotate; manual ones are kept.
pub fn backup(paths: &Paths, profile: Profile, label: &str, auto: bool, keep_auto: u32) -> Res<Option<Backup>> {
    let src = paths.saves_dir(profile);
    if !src.is_dir() {
        return Ok(None);
    }
    let dir = backup_dir(paths, profile);
    fs::create_dir_all(&dir).map_err(err("crear la carpeta de copias"))?;
    let kind = if auto { "auto" } else { "manual" };
    let clean: String = label
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .chars()
        .take(40)
        .collect();
    let name = if clean.is_empty() { format!("{kind}-{}.zip", stamp()) } else { format!("{kind}-{}-{clean}.zip", stamp()) };
    let dest = dir.join(&name);
    // Written under another name and renamed when complete: a copy that fails halfway (a locked
    // file, a full disk) never shows up as a backup nor counts among the automatic ones.
    let part = dir.join(format!("~{name}.part"));
    let files = match zip_dir(&src, &part) {
        Ok(n) => n,
        Err(e) => {
            let _ = fs::remove_file(&part);
            return Err(e);
        }
    };
    if files == 0 {
        let _ = fs::remove_file(&part);
        return Ok(None);
    }
    if let Err(e) = fs::rename(&part, &dest) {
        let _ = fs::remove_file(&part);
        return Err(format!("guardar la copia: {e}"));
    }
    if auto {
        rotate(&dir, "auto-", keep_auto.max(1) as usize);
    }
    Ok(list_backups(paths, profile).into_iter().find(|b| b.name == name))
}

pub fn list_backups(paths: &Paths, profile: Profile) -> Vec<Backup> {
    let dir = backup_dir(paths, profile);
    let mut out: Vec<Backup> = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().map(|x| x == "zip").unwrap_or(false))
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let meta = e.metadata().ok();
            let created = meta.as_ref().and_then(|m| m.modified().ok()).map(|t| fmt_time(t).0).unwrap_or_default();
            let stem = name.trim_end_matches(".zip");
            let parts: Vec<&str> = stem.splitn(4, '-').collect();
            let label = parts.get(3).map(|s| s.replace('-', " ")).unwrap_or_default();
            Backup {
                file: e.path().to_string_lossy().into_owned(),
                name: name.clone(),
                size: meta.map(|m| m.len()).unwrap_or(0),
                created,
                auto: name.starts_with("auto-"),
                label,
            }
        })
        .collect();
    out.sort_by(|a, b| b.name[b.name.find('-').unwrap_or(0)..].cmp(&a.name[a.name.find('-').unwrap_or(0)..]));
    out
}

fn backup_file_in_profile(paths: &Paths, profile: Profile, file: &str) -> Res<PathBuf> {
    let p = PathBuf::from(file);
    let dir = backup_dir(paths, profile);
    let canon_dir = dir.canonicalize().map_err(err("buscar las copias"))?;
    let canon = p.canonicalize().map_err(err("buscar la copia"))?;
    if !canon.starts_with(&canon_dir) {
        return Err("esa copia no es de este perfil".into());
    }
    Ok(canon)
}

/// Restores a zip over the profile's saves. The current saves are zipped first.
pub fn restore(paths: &Paths, profile: Profile, file: &str, keep_auto: u32) -> Res<String> {
    ensure_not_running("restaurar partidas")?;
    let zip_path = backup_file_in_profile(paths, profile, file)?;
    put_zip_in_place(paths, profile, &zip_path, "", "antes-de-restaurar", keep_auto, false)
}

/// Puts the zip's saves tree (found under `prefix`) in place of the profile's saves, backed up first and
/// swapped by rename. With `merge`, only the slots the zip brings are replaced: every other slot (the player
/// profile, the game's settings, the other saves) is kept as it is.
fn put_zip_in_place(paths: &Paths, profile: Profile, zip_path: &Path, prefix: &str, label: &str, keep_auto: u32, merge: bool) -> Res<String> {
    let before = backup(paths, profile, label, false, keep_auto)?;
    let saves = paths.saves_dir(profile);
    if let Some(parent) = saves.parent() {
        fs::create_dir_all(parent).map_err(err("preparar la carpeta de partidas"))?;
    }
    let staging = saves.with_file_name(format!("saves.restoring-{}", stamp()));
    fs::create_dir_all(&staging).map_err(err("preparar la restauración"))?;
    let extracted = (|| -> Res<()> {
        let f = File::open(zip_path).map_err(err("abrir el zip"))?;
        let mut z = zip::ZipArchive::new(f).map_err(err("leer el zip"))?;
        if merge && saves.is_dir() {
            copy_dir(&saves, &staging)?;
            // Take out the slots the zip replaces (any hash and version of the same slot name).
            for i in 0..z.len() {
                let entry = z.by_index(i).map_err(err("leer el zip"))?;
                let Some(rel) = entry.enclosed_name() else { continue };
                let rel = rel.to_string_lossy().replace('\\', "/");
                let Some(inner) = rel.strip_prefix(prefix) else { continue };
                let c: Vec<&str> = inner.split('/').collect();
                if c.len() < 4 || !c[2].contains('~') {
                    continue;
                }
                let slot = c[2].split('~').next().unwrap_or("");
                let parent = staging.join(c[0]).join(c[1]);
                if let Ok(rd) = fs::read_dir(&parent) {
                    for e in rd.flatten() {
                        let n = e.file_name().to_string_lossy().into_owned();
                        if n.split('~').next() == Some(slot) && e.path().is_dir() {
                            fs::remove_dir_all(e.path()).map_err(err("quitar una ranura que se sustituye"))?;
                        }
                    }
                }
            }
        }
        for i in 0..z.len() {
            let mut entry = z.by_index(i).map_err(err("leer el zip"))?;
            let Some(rel) = entry.enclosed_name() else { continue };
            let rel = rel.to_string_lossy().replace('\\', "/");
            let Some(inner) = rel.strip_prefix(prefix) else { continue };
            if inner.is_empty() {
                continue;
            }
            let out = staging.join(inner);
            if entry.is_dir() {
                fs::create_dir_all(&out).map_err(err("restaurar"))?;
            } else {
                if let Some(parent) = out.parent() {
                    fs::create_dir_all(parent).map_err(err("restaurar"))?;
                }
                let mut buf = vec![];
                entry.read_to_end(&mut buf).map_err(err("restaurar"))?;
                fs::write(&out, buf).map_err(err("restaurar"))?;
            }
        }
        Ok(())
    })();
    if let Err(e) = extracted {
        let _ = fs::remove_dir_all(&staging);
        return Err(e);
    }
    // Swap: the old folder is renamed aside (kept), the new one takes its place.
    let aside = saves.with_file_name(format!("saves.before-restore-{}", stamp()));
    if saves.exists() {
        fs::rename(&saves, &aside).map_err(err("apartar las partidas actuales"))?;
    }
    if let Err(e) = fs::rename(&staging, &saves) {
        let _ = fs::rename(&aside, &saves);
        return Err(format!("no se pudo colocar la copia: {e}"));
    }
    // The aside folder is safe to remove: a zip of it was made above.
    if before.is_some() {
        let _ = fs::remove_dir_all(&aside);
    }
    Ok(before.map(|b| b.name).unwrap_or_default())
}

#[derive(Serialize)]
pub struct ImportPreview {
    pub path: String,
    /// Where the saves tree starts inside the zip ("" when at its root).
    pub prefix: String,
    pub files: usize,
    pub size: u64,
    /// Names of the story saves (SARC slots), newest version of each, as the game shows them.
    pub partidas: Vec<String>,
    pub has_profile: bool,
}

fn is_hex(s: &str, n: usize) -> bool {
    s.len() == n && s.chars().all(|c| c.is_ascii_hexdigit())
}

fn is_uuid(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.len() == 5 && [8, 4, 4, 4, 12].iter().zip(&parts).all(|(n, p)| is_hex(p, *n))
}

/// <user (16 hex)>/<uuid>/<Slot~hash>/v<N>/<file>: returns (prefix, uuid, slot, version) for an entry in that layout.
fn save_parts(name: &str) -> Option<(String, String, String, u32)> {
    let c: Vec<&str> = name.split('/').collect();
    for i in 0..c.len().saturating_sub(4) {
        if is_hex(c[i], 16) && is_uuid(c[i + 1]) && c[i + 2].contains('~') {
            if let Some(v) = c[i + 3].strip_prefix('v').and_then(|x| x.parse::<u32>().ok()) {
                let prefix = if i == 0 { String::new() } else { format!("{}/", c[..i].join("/")) };
                return Some((prefix, c[i + 1].to_ascii_lowercase(), c[i + 2].to_string(), v));
            }
        }
    }
    None
}

/// Reads a zip without extracting it: where its game saves are, and which ones.
pub fn inspect_import(path: &str) -> Res<ImportPreview> {
    let zip_path = PathBuf::from(path);
    let f = File::open(&zip_path).map_err(err("abrir el zip"))?;
    let mut z = zip::ZipArchive::new(f).map_err(|_| "no es un .zip válido".to_string())?;
    let mut prefixes: Vec<String> = vec![];
    let mut newest: std::collections::HashMap<String, (u32, usize)> = Default::default();
    let (mut files, mut size) = (0usize, 0u64);
    let mut wrong_title = None;
    for i in 0..z.len() {
        let entry = z.by_index(i).map_err(err("leer el zip"))?;
        if entry.is_dir() {
            continue;
        }
        let Some(rel) = entry.enclosed_name() else {
            return Err("el zip tiene rutas no seguras (con .. o absolutas): no se importa".into());
        };
        let rel = rel.to_string_lossy().replace('\\', "/");
        let Some((prefix, uuid, slot, v)) = save_parts(&rel) else { continue };
        if !uuid.ends_with(&TITLE_ID.to_ascii_lowercase()) {
            wrong_title = Some(uuid);
            continue;
        }
        if !prefixes.contains(&prefix) {
            prefixes.push(prefix);
        }
        files += 1;
        size += entry.size();
        if rel.ends_with("/0") {
            let e = newest.entry(slot).or_insert((v, i));
            if v >= e.0 {
                *e = (v, i);
            }
        }
    }
    if prefixes.len() > 1 {
        return Err(format!("el zip tiene varias carpetas de partidas ({}): deja solo una", prefixes.join(", ")));
    }
    let Some(prefix) = prefixes.pop() else {
        return Err(match wrong_title {
            Some(u) => format!("las partidas del zip son de otro juego ({u}), no de este juego"),
            None => "no encuentro partidas del juego en este zip. Tiene que llevar la carpeta saves de LarpCity (0009000000000001\\...\\Ranura~...\\vN\\0)".into(),
        });
    };
    if size > 2 * 1024 * 1024 * 1024 {
        return Err("el zip ocupa más de 2 GB descomprimido: no parece un zip de partidas".into());
    }
    let (mut partidas, mut has_profile, mut asav) = (vec![], false, 0);
    let mut slots: Vec<(String, (u32, usize))> = newest.into_iter().collect();
    slots.sort();
    for (slot, (_, idx)) in slots {
        let mut entry = z.by_index(idx).map_err(err("leer el zip"))?;
        let mut head = [0u8; 0x128];
        if entry.read_exact(&mut head).is_err() || &head[0..4] != b"ASAV" {
            continue;
        }
        asav += 1;
        let u: Vec<u16> = head[0x28..0x128].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let end = u.iter().position(|&x| x == 0).unwrap_or(u.len());
        let name = String::from_utf16_lossy(&u[..end]);
        if slot.starts_with("SARC") {
            partidas.push(if name.is_empty() { slot.split('~').next().unwrap_or("").to_string() } else { name });
        } else if slot.starts_with("Player") {
            has_profile = true;
        }
    }
    if asav == 0 {
        return Err("los archivos del zip tienen la forma de partidas, pero ninguno es un guardado del juego (falta la cabecera ASAV)".into());
    }
    Ok(ImportPreview { path: path.into(), prefix, files, size, partidas, has_profile })
}

/// Adds the saves in a zip from anywhere to the profile (checked first, backed up first): the slots it brings
/// replace the profile's slots of the same name; everything else stays.
pub fn import_saves(paths: &Paths, profile: Profile, path: &str, keep_auto: u32) -> Res<String> {
    ensure_not_running("importar partidas")?;
    let preview = inspect_import(path)?;
    put_zip_in_place(paths, profile, Path::new(path), &preview.prefix, "antes-de-importar", keep_auto, true)
}

pub fn delete_backup(paths: &Paths, profile: Profile, file: &str) -> Res<()> {
    let p = backup_file_in_profile(paths, profile, file)?;
    fs::remove_file(p).map_err(err("borrar la copia"))
}

/// Creates the sandbox data folder. With `copy_saves`, it starts from a copy of the main
/// saves; its settings.ini always starts as a copy of the main one (same graphics).
pub fn init_sandbox(paths: &Paths, copy_saves: bool) -> Res<String> {
    init_profile(paths, Profile::Sandbox, copy_saves)
}

/// Same for any profile other than historia (sandbox, co-op).
pub fn init_profile(paths: &Paths, profile: Profile, copy_saves: bool) -> Res<String> {
    init_profile_from(paths, profile, if copy_saves { Some(Profile::Main) } else { None })
}

/// Prepares `profile`; with `from`, its saves become a copy of that profile's (a backup of the
/// ones it had is kept first). The co-op profile can start from historia or from sandbox.
pub fn init_profile_from(paths: &Paths, profile: Profile, from: Option<Profile>) -> Res<String> {
    if from == Some(profile) {
        return Err("el perfil de origen y el de destino son el mismo".into());
    }
    if profile == Profile::Main {
        return Err("historia ya es tu perfil".into());
    }
    ensure_not_running("preparar el perfil")?;
    let main_title = paths.title_dir(Profile::Main);
    let sb_title = paths.title_dir(profile);
    fs::create_dir_all(&sb_title).map_err(err("crear la carpeta del perfil"))?;
    let mut done = vec![];
    let settings = main_title.join("settings.ini");
    if settings.is_file() && !sb_title.join("settings.ini").exists() {
        fs::copy(&settings, sb_title.join("settings.ini")).map_err(err("copiar settings.ini"))?;
        done.push("ajustes copiados");
    }
    if let Some(from) = from {
        let src = paths.saves_dir(from);
        let dst = paths.saves_dir(profile);
        if !src.is_dir() {
            return Err(format!("el perfil {} no tiene partidas que copiar", profile_name(from)));
        }
        if dst.exists() && fs::read_dir(&dst).map(|mut r| r.next().is_some()).unwrap_or(false) {
            backup(paths, profile, &format!("antes-de-copiar-{}", profile_name(from)), false, 10)?;
            let aside = dst.with_file_name(format!("saves.replaced-{}", stamp()));
            fs::rename(&dst, &aside).map_err(err("apartar las partidas del perfil"))?;
            let _ = fs::remove_dir_all(&aside);
        }
        if src.is_dir() {
            copy_dir(&src, &dst)?;
            done.push(if from == Profile::Sandbox { "partidas copiadas desde sandbox" } else { "partidas copiadas desde historia" });
        }
    }
    Ok(done.join(", "))
}

fn profile_name(p: Profile) -> &'static str {
    match p {
        Profile::Main => "historia",
        Profile::Sandbox => "sandbox",
        Profile::Coop => "co-op",
    }
}

#[cfg(test)]
mod import_tests {
    use super::*;

    /// A backup that cannot be completed leaves no zip behind; a good one is listed.
    #[test]
    fn a_failed_backup_leaves_nothing() {
        let root = std::env::temp_dir().join(format!("ocaso-saves-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::create_dir_all(root.join("data")).unwrap();
        fs::write(root.join("bin").join("larp.exe"), b"MZ").unwrap();
        let paths = Paths::new(&root.to_string_lossy()).unwrap();
        let saves = paths.saves_dir(Profile::Main);
        fs::create_dir_all(saves.join("a")).unwrap();
        fs::write(saves.join("a").join("0"), b"partida").unwrap();
        let ok = backup(&paths, Profile::Main, "", true, 10).unwrap().unwrap();
        assert!(ok.auto && ok.size > 0);
        // a file the copy cannot read: Windows will not open a file that is held exclusively
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let _held = fs::OpenOptions::new().read(true).write(true).share_mode(0).open(saves.join("a").join("0")).unwrap();
            assert!(backup(&paths, Profile::Main, "rota", true, 10).is_err());
            let names: Vec<String> = fs::read_dir(backup_dir(&paths, Profile::Main)).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            assert_eq!(names.len(), 1, "{names:?}");
        }
        assert_eq!(list_backups(&paths, Profile::Main).len(), 1);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn finds_the_saves_tree_anywhere() {
        let n = "mis cosas/data/7952987A/saves/0009000000000001/00000000-0000-0000-0000-00007952987a/SARC0015~ab12/v270/0";
        let (prefix, uuid, slot, v) = save_parts(n).unwrap();
        assert_eq!(prefix, "mis cosas/data/7952987A/saves/");
        assert!(uuid.ends_with("7952987a"));
        assert_eq!((slot.as_str(), v), ("SARC0015~ab12", 270));
        assert_eq!(save_parts("0009000000000001/00000000-0000-0000-0000-00007952987a/Player~1/v78/manifest").unwrap().0, "");
        assert!(save_parts("fotos/vacaciones/v1/0").is_none());
    }
}
