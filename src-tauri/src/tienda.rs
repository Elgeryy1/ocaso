//! The mod store. Its catalogue lives on GitHub (Elgeryy1/ocaso, tienda/catalogo-2.json; catalogo.json
//! stays for Ocaso 2.1.9, which does not know add-ons) so mods are
//! added there without a new Ocaso; the app only shows what the port being played can load.
//!
//! Each entry is a mod checked by hand: open source, single-player, its file a release on its own
//! GitHub repository, pinned by SHA-256. Ocaso refuses a download from anywhere else, one whose
//! hash differs, and paths that would leave the port's folder. Where its files go is what the
//! mod's own guide says for each port:
//!   * `library`: a folder of the zip that becomes a mod in Ocaso's library (enhanced\mods), put in
//!     <port>\mods by the launch sync, per profile, like any mod added by hand;
//!   * `beside_exe`: files put where the port's exe is (bin\ for LarpCity, beside vodka.exe for
//!     VODKA), such as a loader DLL. Whatever was there is backed up and comes back on removal.
//! A trainer (a menu with god mode and the like) is never loaded in co-op: its library mod is not
//! enabled there, and co-op does not start while one sits beside the exe.

use crate::util::{err, Paths, Res};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const CATALOG_URL: &str = "https://raw.githubusercontent.com/Elgeryy1/ocaso/main/tienda/catalogo-2.json";
const MAX_DOWNLOAD: u64 = 256 * 1024 * 1024;

#[derive(Deserialize, Serialize, Clone)]
pub struct Catalog {
    pub version: u32,
    pub mods: Vec<Entry>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub author: String,
    /// Its GitHub repository; every download must be one of its releases.
    pub page: String,
    pub license: String,
    pub about: String,
    /// How to use it once in the game (its key, its menu).
    #[serde(default)]
    pub how: String,
    /// A menu with cheats (god mode, money...): story and sandbox only, never co-op.
    #[serde(default)]
    pub trainer: bool,
    /// The file it loads through beside the exe ("xinput1_4.dll"): two mods with the same one
    /// cannot be installed together.
    #[serde(default)]
    pub loader: String,
    /// Store mods it needs installed first (a Kerosene addon needs "kerosene").
    #[serde(default)]
    pub requires: Vec<String>,
    pub builds: Vec<Build>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct Build {
    /// Ocaso's port kinds it is for: "larpcity", "vodka".
    pub ports: Vec<String>,
    pub version: String,
    pub url: String,
    pub sha256: String,
    #[serde(default)]
    pub size: u64,
    /// Folder inside the zip whose content becomes the library mod ("" for none, "." for the whole zip).
    #[serde(default)]
    pub library: String,
    /// Only these zip paths (files, or folders ending in "/") go into the library; empty for all.
    #[serde(default)]
    pub library_only: Vec<String>,
    /// What goes beside the exe: files, or folders ending in "/", as paths inside the zip.
    #[serde(default)]
    pub beside_exe: Vec<String>,
    /// The part of those paths that is dropped ("bin/" puts bin/x.dll as x.dll).
    #[serde(default)]
    pub beside_base: String,
    /// A folder beside the exe they go into ("scripts/" for a VISE script).
    #[serde(default)]
    pub beside_dir: String,
    /// Settings files beside the exe that are never overwritten once there.
    #[serde(default)]
    pub keep: Vec<String>,
}

/// What Ocaso installed, in enhanced\tienda\<id>.json.
#[derive(Deserialize, Serialize, Clone, Default)]
pub struct Installed {
    pub id: String,
    pub name: String,
    pub version: String,
    pub trainer: bool,
    pub loader: String,
    /// The library mod it made ("" for none).
    pub library_id: String,
    /// Files put beside the exe, relative to that folder.
    pub placed: Vec<String>,
    /// Files that were there before, relative, and where their copy is.
    pub backups: Vec<(String, String)>,
    /// Store mods it needs (they cannot be removed while it is in).
    #[serde(default)]
    pub requires: Vec<String>,
}

#[derive(Serialize, Clone)]
pub struct Offer {
    #[serde(flatten)]
    pub entry: Entry,
    /// The build for the port being played.
    pub build: Build,
    /// The version installed in this port ("" when it is not).
    pub installed: String,
    /// Why it cannot be installed now (another mod uses its loader...), "" when it can.
    pub blocked: String,
}

#[derive(Serialize)]
pub struct Shop {
    pub port_name: String,
    pub port_kind: String,
    pub offers: Vec<Offer>,
    /// Installed here but no longer in the catalogue (or not for this port): it can still be removed.
    pub orphans: Vec<Installed>,
    /// Why the catalogue could not be read ("" when it was).
    pub error: String,
}

fn client() -> Res<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .user_agent(concat!("Ocaso/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .timeout(std::time::Duration::from_secs(600))
        .build()
        .map_err(err("preparar la conexión"))
}

pub fn fetch_catalog() -> Res<Catalog> {
    let text = client()?
        .get(CATALOG_URL)
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("no se pudo leer la tienda de GitHub ({e})"))?
        .text()
        .map_err(err("leer la tienda"))?;
    parse_catalog(&text)
}

pub fn parse_catalog(text: &str) -> Res<Catalog> {
    let c: Catalog = serde_json::from_str(text).map_err(|e| format!("la tienda tiene un formato que esta versión de Ocaso no entiende ({e}): actualiza Ocaso"))?;
    if c.version != 2 {
        return Err("la tienda es de una versión más nueva de Ocaso: actualízalo en «ajustes»".into());
    }
    Ok(c)
}

/// The rules every entry meets before anything is downloaded.
fn check_entry(e: &Entry, b: &Build) -> Res<()> {
    let id_ok = !e.id.is_empty() && e.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !id_ok {
        return Err(format!("{}: identificador no válido", e.name));
    }
    let repo = e.page.trim_end_matches('/');
    if !repo.starts_with("https://github.com/") || repo.matches('/').count() != 4 {
        return Err(format!("{}: su página no es un repositorio de GitHub", e.name));
    }
    if !b.url.starts_with(&format!("{repo}/releases/download/")) {
        return Err(format!("{}: el archivo no es una versión publicada en su propio GitHub, no lo descargo", e.name));
    }
    if b.sha256.len() != 64 || !b.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("{}: la tienda no trae su SHA-256", e.name));
    }
    if b.library.is_empty() && b.beside_exe.is_empty() {
        return Err(format!("{}: la tienda no dice dónde van sus archivos", e.name));
    }
    if e.requires.iter().any(|r| r == &e.id || r.is_empty()) {
        return Err(format!("{}: dependencias no válidas", e.name));
    }
    if !e.loader.is_empty() && (e.loader.contains(['/', '\\']) || e.loader.contains("..")) {
        return Err(format!("{}: cargador no válido", e.name));
    }
    Ok(())
}

fn port_kind(paths: &Paths) -> &'static str {
    if paths.vodka { "vodka" } else { "larpcity" }
}

/// Where a port loads files "beside the exe" from: bin\ (LarpCity) or beside vodka.exe.
pub fn exe_dir(paths: &Paths) -> PathBuf {
    if paths.vodka { paths.root.clone() } else { paths.root.join("bin") }
}

fn store_dir(paths: &Paths) -> PathBuf {
    paths.enhanced().join("tienda")
}

pub fn installed(paths: &Paths) -> Vec<Installed> {
    let mut v: Vec<Installed> = fs::read_dir(store_dir(paths))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| fs::read_to_string(e.path()).ok())
        .filter_map(|s| serde_json::from_str(&s).ok())
        .collect();
    v.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    v
}

fn save_installed(paths: &Paths, i: &Installed) -> Res<()> {
    fs::create_dir_all(store_dir(paths)).map_err(err("crear la carpeta de la tienda"))?;
    fs::write(store_dir(paths).join(format!("{}.json", i.id)), serde_json::to_string_pretty(i).unwrap()).map_err(err("guardar lo instalado"))
}

/// Library mods the store made for trainers: never enabled in co-op.
pub fn trainer_library_ids(paths: &Paths) -> Vec<String> {
    installed(paths).into_iter().filter(|i| i.trainer && !i.library_id.is_empty()).map(|i| i.library_id).collect()
}

/// A trainer that loads from beside the exe (it would load in co-op too), by name.
pub fn trainer_beside_exe(paths: &Paths) -> Option<String> {
    installed(paths).into_iter().find(|i| i.trainer && i.library_id.is_empty() && !i.placed.is_empty()).map(|i| i.name)
}

fn blocked(paths: &Paths, e: &Entry, mine: &[Installed]) -> String {
    for r in &e.requires {
        if !mine.iter().any(|i| &i.id == r) {
            return format!("necesita {r} instalado: instálalo antes desde esta misma tienda");
        }
    }
    if e.loader.is_empty() {
        return String::new();
    }
    if let Some(o) = mine.iter().find(|i| i.id != e.id && i.loader.eq_ignore_ascii_case(&e.loader)) {
        return format!("usa el mismo cargador ({}) que {}: quita {} para instalar este", e.loader, o.name, o.name);
    }
    let ours = mine.iter().any(|i| i.id == e.id);
    if !ours && exe_dir(paths).join(&e.loader).exists() {
        return format!("ya hay un {} de otro mod junto al juego ({}): quítalo antes para no pisarlo", e.loader, exe_dir(paths).display());
    }
    String::new()
}

/// The store for the port being played: only what it can load.
pub fn shop(paths: &Paths, port_name: &str, catalog: Res<Catalog>) -> Shop {
    let kind = port_kind(paths);
    let mine = installed(paths);
    let mut s = Shop { port_name: port_name.to_string(), port_kind: kind.to_string(), offers: vec![], orphans: vec![], error: String::new() };
    match catalog {
        Ok(c) => {
            for e in c.mods {
                let Some(b) = e.builds.iter().find(|b| b.ports.iter().any(|p| p == kind)).cloned() else { continue };
                if check_entry(&e, &b).is_err() {
                    continue;
                }
                let installed = mine.iter().find(|i| i.id == e.id).map(|i| i.version.clone()).unwrap_or_default();
                let blocked = blocked(paths, &e, &mine);
                s.offers.push(Offer { entry: e, build: b, installed, blocked });
            }
            s.orphans = mine.into_iter().filter(|i| !s.offers.iter().any(|o| o.entry.id == i.id)).collect();
        }
        Err(e) => {
            s.error = e;
            s.orphans = mine;
        }
    }
    s
}

fn download(url: &str, dest: &Path, want: &str, progress: &impl Fn(u64, u64, &str), what: &str) -> Res<()> {
    let mut resp = client()?.get(url).send().and_then(|r| r.error_for_status()).map_err(err("descargar"))?;
    let total = resp.content_length().unwrap_or(0);
    if total > MAX_DOWNLOAD {
        return Err(format!("{what}: el archivo es demasiado grande, no lo descargo"));
    }
    let mut f = File::create(dest).map_err(err("guardar la descarga"))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut done = 0u64;
    loop {
        let n = resp.read(&mut buf).map_err(err("descargar"))?;
        if n == 0 {
            break;
        }
        done += n as u64;
        if done > MAX_DOWNLOAD {
            return Err(format!("{what}: el archivo es demasiado grande, descarga descartada"));
        }
        f.write_all(&buf[..n]).map_err(err("guardar la descarga"))?;
        h.update(&buf[..n]);
        progress(done, total, what);
    }
    let got: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if !got.eq_ignore_ascii_case(want) {
        return Err(format!("{what}: el SHA-256 no coincide con el de la tienda, descarga descartada"));
    }
    Ok(())
}

/// A zip entry's path, or None when it would leave the folder it goes into.
fn safe_rel(name: &str) -> Option<PathBuf> {
    let p = Path::new(name);
    if name.contains(':') || p.is_absolute() || p.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
        return None;
    }
    Some(p.to_path_buf())
}

fn under(name: &str, item: &str) -> bool {
    if let Some(dir) = item.strip_suffix('/') {
        name.starts_with(&format!("{dir}/"))
    } else {
        name == item
    }
}

/// Installs (or updates to) the catalogue's build of `e` for this port. Returns a line for the player.
pub fn install(paths: &Paths, e: &Entry, progress: impl Fn(u64, u64, &str)) -> Res<String> {
    crate::util::ensure_no_port_running("instalar un mod")?;
    let kind = port_kind(paths);
    let b = e.builds.iter().find(|b| b.ports.iter().any(|p| p == kind)).ok_or_else(|| format!("{} no es para este port", e.name))?.clone();
    check_entry(e, &b)?;
    let mine = installed(paths);
    let why = blocked(paths, e, &mine);
    if !why.is_empty() {
        return Err(why);
    }
    let old = mine.into_iter().find(|i| i.id == e.id);
    static RUN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = RUN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let stage = std::env::temp_dir().join(format!("ocaso-tienda-{}-{}-{}-{n}", e.id, std::process::id(), crate::util::stamp()));
    let _ = fs::remove_dir_all(&stage);
    fs::create_dir_all(&stage).map_err(err("crear una carpeta temporal"))?;
    let result = install_staged(paths, e, &b, old, &stage, &progress);
    let _ = fs::remove_dir_all(&stage);
    result
}

fn install_staged(paths: &Paths, e: &Entry, b: &Build, old: Option<Installed>, stage: &Path, progress: &impl Fn(u64, u64, &str)) -> Res<String> {
    let archive = stage.join("descarga.zip");
    download(&b.url, &archive, &b.sha256, progress, &format!("descargando {}", e.name))?;
    progress(0, 0, &format!("instalando {}", e.name));
    // Everything comes out of the zip into the staging folder first: a bad entry stops it here.
    let lib_stage = stage.join("biblioteca");
    let beside_stage = stage.join("junto");
    let whole_zip = b.library == "." || b.library == "/";
    let lib_prefix = if b.library.is_empty() || whole_zip { String::new() } else { format!("{}/", b.library.trim_end_matches('/')) };
    let mut beside: Vec<String> = vec![];
    // Where an entry goes: (into the library?, its path there), or None when it is not used.
    let mut route = |name: &str| -> Res<Option<(bool, PathBuf)>> {
        let lib_wanted = b.library_only.is_empty() || b.library_only.iter().any(|it| under(name, it));
        let (lib, rel) = if lib_wanted && !lib_prefix.is_empty() && name.starts_with(&lib_prefix) {
            (true, name[lib_prefix.len()..].to_string())
        } else if b.beside_exe.iter().any(|it| under(name, it)) {
            let rel = format!("{}{}", b.beside_dir, name.strip_prefix(&b.beside_base).unwrap_or(name));
            beside.push(rel.clone());
            (false, rel)
        } else if whole_zip && lib_wanted {
            (true, name.to_string())
        } else {
            return Ok(None);
        };
        let p = safe_rel(&rel).ok_or_else(|| format!("{}: la descarga trae una ruta no válida ({name}), no la instalo", e.name))?;
        Ok(Some((lib, p)))
    };
    let write = |lib: bool, rel: &Path, r: &mut dyn Read| -> Res<()> {
        let out = if lib { lib_stage.join(rel) } else { beside_stage.join(rel) };
        fs::create_dir_all(out.parent().unwrap()).map_err(err("descomprimir"))?;
        let mut w = File::create(&out).map_err(err("descomprimir"))?;
        std::io::copy(r, &mut w).map_err(err("descomprimir"))?;
        Ok(())
    };
    let mut head = [0u8; 2];
    let is_zip = File::open(&archive).and_then(|mut f| f.read_exact(&mut head)).is_ok() && &head == b"PK";
    if is_zip {
        let mut z = zip::ZipArchive::new(File::open(&archive).map_err(err("abrir la descarga"))?).map_err(err("leer la descarga"))?;
        for i in 0..z.len() {
            let mut f = z.by_index(i).map_err(err("leer la descarga"))?;
            if f.is_dir() {
                continue;
            }
            let name = f.name().replace('\\', "/");
            if let Some((lib, rel)) = route(&name)? {
                write(lib, &rel, &mut f)?;
            }
        }
    } else {
        // A mod published as one file (a .luau script, an .asi): its name is the URL's last part.
        let name = b.url.rsplit('/').next().unwrap_or_default().to_string();
        if let Some((lib, rel)) = route(&name)? {
            write(lib, &rel, &mut File::open(&archive).map_err(err("abrir la descarga"))?)?;
        }
    }
    if (whole_zip || !lib_prefix.is_empty()) && !lib_stage.is_dir() {
        return Err(format!("{}: falta su carpeta {} en la descarga", e.name, b.library));
    }
    if !b.beside_exe.is_empty() && beside.is_empty() {
        return Err(format!("{}: faltan sus archivos en la descarga", e.name));
    }

    // 1. The library mod. On an update, files the mod wrote while playing (its settings, saved
    //    outfits...) come along: whatever the old copy has that the new zip does not.
    let mut library_id = String::new();
    if lib_stage.is_dir() {
        if let Some(o) = old.as_ref().filter(|o| !o.library_id.is_empty()) {
            let old_dir = crate::mods::library_dir(paths, &o.library_id);
            carry_user_files(&old_dir, &old_dir, &lib_stage);
        }
        let info = crate::mods::add(paths, vec![lib_stage.to_string_lossy().into_owned()], Some(e.name.clone()))?;
        library_id = info.id.clone();
        let src = format!("tienda: {} {}", e.page, b.version);
        crate::mods::set_source(paths, &library_id, &src)?;
        crate::mods::set_enabled(paths, &library_id, crate::util::Profile::Main, true)?;
        crate::mods::set_enabled(paths, &library_id, crate::util::Profile::Sandbox, true)?;
        if !e.trainer {
            if let Some(o) = old.as_ref() {
                if !o.library_id.is_empty() && crate::mods::enabled_in(paths, &o.library_id, crate::util::Profile::Coop) {
                    crate::mods::set_enabled(paths, &library_id, crate::util::Profile::Coop, true)?;
                }
            }
        }
    }

    // 2. Beside the exe. A file that is ours from the old version is replaced; anything else is
    //    backed up first; settings files in `keep` stay as they are.
    let dir = exe_dir(paths);
    let mut inst = Installed { id: e.id.clone(), name: e.name.clone(), version: b.version.clone(), trainer: e.trainer, loader: e.loader.clone(), library_id: library_id.clone(), placed: vec![], backups: old.as_ref().map(|o| o.backups.clone()).unwrap_or_default(), requires: e.requires.clone() };
    let backup_root = paths.backups().join(format!("tienda-{}-{}", e.id, crate::util::stamp()));
    let prior = inst.backups.len();
    let placing = (|| -> Res<()> {
        for rel in &beside {
            let to = dir.join(rel);
            let was_ours = old.as_ref().is_some_and(|o| o.placed.iter().any(|p| p.eq_ignore_ascii_case(rel)));
            if to.exists() && b.keep.iter().any(|k| k.eq_ignore_ascii_case(rel)) {
                // The player's own settings: left alone, and still theirs if the mod goes.
                if was_ours {
                    inst.placed.push(rel.clone());
                }
                continue;
            }
            if to.exists() && !was_ours {
                let copy = backup_root.join(rel);
                fs::create_dir_all(copy.parent().unwrap()).map_err(err("hacer la copia de seguridad"))?;
                fs::copy(&to, &copy).map_err(err("hacer la copia de seguridad"))?;
                inst.backups.push((rel.clone(), copy.to_string_lossy().into_owned()));
            }
            fs::create_dir_all(to.parent().unwrap()).map_err(err("crear la carpeta"))?;
            fs::copy(beside_stage.join(rel), &to).map_err(err("poner un archivo del mod"))?;
            inst.placed.push(rel.clone());
        }
        // An update that no longer ships a file of the old one: it goes (only files that were ours).
        if let Some(o) = old.as_ref() {
            for p in o.placed.iter().filter(|p| !inst.placed.iter().any(|q| q.eq_ignore_ascii_case(p))) {
                let _ = fs::remove_file(dir.join(p));
            }
        }
        Ok(())
    })();
    if let Err(x) = placing {
        // Undo: what was placed goes, what this run backed up comes back, the new library mod goes.
        undo_beside(&dir, &Installed { placed: inst.placed.clone(), backups: inst.backups[prior..].to_vec(), ..Default::default() });
        if !library_id.is_empty() {
            let _ = crate::mods::remove(paths, &library_id);
        }
        return Err(x);
    }
    if let Some(o) = old.as_ref().filter(|o| !o.library_id.is_empty() && o.library_id != library_id) {
        let _ = crate::mods::remove(paths, &o.library_id);
    }
    save_installed(paths, &inst)?;
    let mut line = match old {
        Some(o) if o.version != b.version => format!("{} actualizado de {} a {}.", e.name, o.version, b.version),
        Some(_) => format!("{} reinstalado.", e.name),
        None => format!("{} {} instalado.", e.name, b.version),
    };
    if e.trainer {
        line.push_str(" Se carga en historia y sandbox, nunca en co-op.");
    }
    if !e.how.is_empty() {
        line.push(' ');
        line.push_str(&e.how);
    }
    Ok(line)
}

fn carry_user_files(base: &Path, dir: &Path, into: &Path) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for x in rd.flatten() {
        let p = x.path();
        let Ok(rel) = p.strip_prefix(base) else { continue };
        if p.is_dir() {
            carry_user_files(base, &p, into);
        } else if rel != Path::new("mod.json") && !into.join(rel).exists() {
            let to = into.join(rel);
            if let Some(parent) = to.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::copy(&p, &to);
        }
    }
}

fn undo_beside(dir: &Path, inst: &Installed) {
    for p in &inst.placed {
        let _ = fs::remove_file(dir.join(p));
    }
    for (rel, copy) in &inst.backups {
        let to = dir.join(rel);
        if let Some(parent) = to.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::copy(copy, &to);
    }
    remove_empty_parents(dir, &inst.placed);
}

fn remove_empty_parents(dir: &Path, rels: &[String]) {
    let mut parents: Vec<PathBuf> = rels.iter().filter_map(|r| Path::new(r).parent().map(|p| p.to_path_buf())).filter(|p| !p.as_os_str().is_empty()).collect();
    parents.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    for p in parents {
        let mut cur = Some(p.as_path());
        while let Some(c) = cur.filter(|c| !c.as_os_str().is_empty()) {
            if fs::remove_dir(dir.join(c)).is_err() {
                break;
            }
            cur = c.parent();
        }
    }
}

/// Takes a mod the store installed out of this port: its files beside the exe go, whatever they
/// replaced comes back, and its library mod is removed.
pub fn remove(paths: &Paths, id: &str) -> Res<String> {
    crate::util::ensure_no_port_running("quitar un mod")?;
    let all = installed(paths);
    if let Some(d) = all.iter().find(|o| o.requires.iter().any(|r| r == id)) {
        return Err(format!("{} lo necesita: quita antes {}", d.name, d.name));
    }
    let i = all.into_iter().find(|i| i.id == id).ok_or("ese mod no está instalado desde la tienda")?;
    undo_beside(&exe_dir(paths), &i);
    if !i.library_id.is_empty() {
        crate::mods::remove(paths, &i.library_id)?;
    }
    fs::remove_file(store_dir(paths).join(format!("{}.json", i.id))).map_err(err("olvidar el mod"))?;
    Ok(if i.backups.is_empty() { format!("{} quitado.", i.name) } else { format!("{} quitado; lo que había antes ha vuelto a su sitio.", i.name) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog_file() -> Catalog {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("tienda").join("catalogo-2.json");
        parse_catalog(&fs::read_to_string(p).unwrap()).unwrap()
    }

    #[test]
    fn the_catalogue_in_the_repo_is_valid() {
        let c = catalog_file();
        assert!(!c.mods.is_empty());
        for e in &c.mods {
            assert!(!e.builds.is_empty(), "{}", e.id);
            for b in &e.builds {
                check_entry(e, b).unwrap();
                assert!(b.ports.iter().all(|p| p == "larpcity" || p == "vodka"), "{} {:?}", e.id, b.ports);
            }
        }
        let mut ids: Vec<_> = c.mods.iter().map(|e| &e.id).collect();
        ids.dedup();
        assert_eq!(ids.len(), c.mods.len());
    }

    #[test]
    fn downloads_only_from_the_mods_own_github() {
        let mut e = catalog_file().mods.remove(0);
        let mut b = e.builds[0].clone();
        b.url = "https://example.com/x.zip".into();
        assert!(check_entry(&e, &b).is_err());
        b.url = "https://github.com/someone-else/repo/releases/download/v1/x.zip".into();
        assert!(check_entry(&e, &b).is_err());
        e.page = "https://gitlab.com/a/b".into();
        assert!(check_entry(&e, &e.builds[0].clone()).is_err());
    }

    #[test]
    fn paths_that_leave_the_folder_are_refused() {
        assert!(safe_rel("../x.dll").is_none());
        assert!(safe_rel("C:/Windows/x.dll").is_none());
        assert!(safe_rel("/etc/x").is_none());
        assert!(safe_rel("a/../../x").is_none());
        assert_eq!(safe_rel("plugins/a.asi").unwrap(), PathBuf::from("plugins/a.asi"));
    }

    fn fake_larp(name: &str) -> (PathBuf, Paths) {
        let root = std::env::temp_dir().join(format!("ocaso-tienda-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::create_dir_all(root.join("data")).unwrap();
        fs::write(root.join("bin").join("larp.exe"), b"MZ").unwrap();
        let paths = Paths::new(&root.to_string_lossy()).unwrap();
        (root, paths)
    }

    /// Kerosene for real, into a test LarpCity: library mod, loader in bin\, never co-op; another
    /// mod's loader is refused; an update keeps what it wrote; removal brings back the old file.
    #[test]
    #[ignore = "downloads Kerosene (4 MB) from GitHub"]
    fn real_kerosene_in_a_test_larpcity() {
        let c = catalog_file();
        let k = c.mods.iter().find(|e| e.id == "kerosene").unwrap().clone();
        let v = c.mods.iter().find(|e| e.id == "vise").unwrap().clone();
        let (root, paths) = fake_larp("k");
        // Someone else's xinput1_4.dll is there: refused, nothing changes.
        fs::write(root.join("bin").join("xinput1_4.dll"), b"otro").unwrap();
        assert!(install(&paths, &k, |_, _, _| ()).unwrap_err().contains("otro mod"));
        fs::remove_file(root.join("bin").join("xinput1_4.dll")).unwrap();
        let line = install(&paths, &k, |_, _, _| ()).unwrap();
        println!("{line}");
        assert!(root.join("bin").join("xinput1_4.dll").is_file());
        let i = installed(&paths).remove(0);
        let lib = crate::mods::library_dir(&paths, &i.library_id);
        assert!(lib.join("ViceHook.dll").is_file() && lib.join("Kerosene.asi").is_file() && lib.join("Kerosene").join("peds.txt").is_file());
        assert!(crate::mods::enabled_in(&paths, &i.library_id, crate::util::Profile::Main));
        assert!(!crate::mods::enabled_in(&paths, &i.library_id, crate::util::Profile::Coop));
        assert!(crate::mods::set_enabled(&paths, &i.library_id, crate::util::Profile::Coop, true).is_err(), "a trainer never goes into co-op");
        // VISE uses the same loader: blocked while Kerosene is in.
        let s = shop(&paths, "Prueba", Ok(c.clone()));
        assert!(s.offers.iter().find(|o| o.entry.id == "vise").unwrap().blocked.contains("Kerosene"));
        assert!(install(&paths, &v, |_, _, _| ()).is_err());
        // Something Kerosene wrote while playing survives a reinstall.
        fs::write(lib.join("Kerosene").join("mis-coches.txt"), b"x").unwrap();
        install(&paths, &k, |_, _, _| ()).unwrap();
        let i2 = installed(&paths).remove(0);
        assert!(crate::mods::library_dir(&paths, &i2.library_id).join("Kerosene").join("mis-coches.txt").is_file());
        assert!(!lib.exists() || i2.library_id == i.library_id, "the old library copy goes");
        println!("{}", remove(&paths, "kerosene").unwrap());
        assert!(!root.join("bin").join("xinput1_4.dll").exists());
        assert!(installed(&paths).is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    /// VISE for real: everything beside larp.exe, its vise.ini kept, co-op refused while it is in,
    /// and removal brings back a file it replaced.
    #[test]
    #[ignore = "downloads VISE (4 MB) from GitHub"]
    fn real_vise_in_a_test_larpcity() {
        let c = catalog_file();
        let v = c.mods.iter().find(|e| e.id == "vise").unwrap().clone();
        let (root, paths) = fake_larp("v");
        let bin = root.join("bin");
        fs::write(bin.join("vise.ini"), b"[vise]\nmio=1\n").unwrap();
        fs::create_dir_all(bin.join("licenses")).unwrap();
        fs::write(bin.join("licenses").join("VISE.txt"), b"de antes").unwrap();
        println!("{}", install(&paths, &v, |_, _, _| ()).unwrap());
        assert!(bin.join("xinput1_4.dll").is_file() && bin.join("vise_core.dll").is_file() && bin.join("plugins").join("vise-menu.asi").is_file());
        assert_eq!(fs::read(bin.join("vise.ini")).unwrap(), b"[vise]\nmio=1\n", "its settings stay");
        assert!(!bin.join("plugins").join(".disabled").exists() && !bin.join("Install-VISE.cmd").exists());
        assert_eq!(trainer_beside_exe(&paths).as_deref(), Some("VISE"));
        remove(&paths, "vise").unwrap();
        assert!(!bin.join("xinput1_4.dll").exists() && !bin.join("plugins").exists());
        assert_eq!(fs::read(bin.join("licenses").join("VISE.txt")).unwrap(), b"de antes");
        assert!(bin.join("vise.ini").is_file() && bin.join("larp.exe").is_file());
        let _ = fs::remove_dir_all(&root);
    }

    /// The add-ons for real: each needs its framework first, single files land in VISE's
    /// scripts\, only the files a mod needs go in, and a framework cannot go while an add-on uses it.
    #[test]
    #[ignore = "downloads about 10 MB of mods from GitHub"]
    fn real_addons_in_a_test_larpcity() {
        let c = catalog_file();
        let get = |id: &str| c.mods.iter().find(|e| e.id == id).unwrap().clone();
        let (root, paths) = fake_larp("addons");
        let bin = root.join("bin");
        assert!(install(&paths, &get("lightbar"), |_, _, _| ()).unwrap_err().contains("necesita vise"));
        install(&paths, &get("vise"), |_, _, _| ()).unwrap();
        install(&paths, &get("lightbar"), |_, _, _| ()).unwrap();
        assert!(bin.join("scripts").join("lightbar.luau").is_file());
        install(&paths, &get("modmee"), |_, _, _| ()).unwrap();
        assert!(bin.join("plugins").join("modmee.asi").is_file() && bin.join("plugins").join("modmee_core").join("modmee_core.dll").is_file());
        assert!(!bin.join("source").exists() && !bin.join("assets").exists());
        install(&paths, &get("quicksilver"), |_, _, _| ()).unwrap();
        install(&paths, &get("flying-cars"), |_, _, _| ()).unwrap();
        install(&paths, &get("simplecamera-vise"), |_, _, _| ()).unwrap();
        assert!(bin.join("plugins").join("SimpleCamera.asi").is_file() && bin.join("plugins").join("FlyingCars.asi").is_file() && bin.join("quicksilver.ini").is_file());
        assert!(remove(&paths, "vise").unwrap_err().contains("lo necesita"));
        for id in ["lightbar", "modmee", "quicksilver", "flying-cars", "simplecamera-vise", "vise"] {
            remove(&paths, id).unwrap();
        }
        assert!(!bin.join("plugins").exists() && !bin.join("scripts").exists() && !bin.join("xinput1_4.dll").exists());
        // The Kerosene side and a mod on its own: only the files each needs go into the library.
        install(&paths, &get("vi-vignette"), |_, _, _| ()).unwrap();
        install(&paths, &get("kerosene"), |_, _, _| ()).unwrap();
        for id in ["spotify-radio", "imz-map-editor", "simplecamera-kerosene"] {
            install(&paths, &get(id), |_, _, _| ()).unwrap();
        }
        let files = |id: &str| {
            let i = installed(&paths).into_iter().find(|i| i.id == id).unwrap();
            let mut v = vec![];
            crate::mods::library_dir(&paths, &i.library_id).read_dir().unwrap().flatten().for_each(|e| v.push(e.file_name().to_string_lossy().into_owned()));
            v.sort();
            v
        };
        assert_eq!(files("spotify-radio"), ["SpotifyRadio.asi", "mod.json"]);
        assert_eq!(files("vi-vignette"), ["mod.json", "vi_vignette.dll"]);
        assert_eq!(files("imz-map-editor"), ["IMZMapEditor", "IMZMapEditor.asi", "mod.json"]);
        assert_eq!(files("simplecamera-kerosene"), ["SimpleCamera.asi", "mod.json"]);
        assert!(remove(&paths, "kerosene").is_err());
        let _ = fs::remove_dir_all(&root);
    }
}