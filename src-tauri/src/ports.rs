//! Ports: the programs that run the game on this PC. Ocaso knows three, picked as the best
//! maintained ones with official, verifiable downloads (see KINDS):
//!
//! - LarpCity (github.com/larpcity/larp): the one Ocaso drives fully (graphics, controls, mods,
//!   saves, co-op). "jugar" and every settings page use the active LarpCity port.
//! - ReVIctory (github.com/ReTerryDavis/ReVIctory): one victory.exe with its own launcher. Ocaso
//!   installs it in a folder of its own and starts it with VICTORY_GAME_DIR, so the game folder
//!   is never touched.
//! - Darner (github.com/tyr0nsur/Darner): one darner.exe. Started with no arguments it looks for
//!   the game beside itself or in DARNER_GAME_DIR (apps/darner/src/bare_start.rs), so Ocaso keeps
//!   it in a folder of its own and starts it with DARNER_GAME_DIR. An older full package
//!   (bin/darner.exe with series-s.cmd) is started with its own .cmd, as its docs ask.
//! - VODKA (github.com/skuza-oss/vodka): a LarpCity fork tuned for NVIDIA RTX, shipped as a zip
//!   with vodka.exe and its own launcher, vodka-launcher.exe. Ocaso unpacks it in a folder of its
//!   own and starts the launcher. Its launcher's first start reads LARP_GAME_DIR, LARP_DATA_DIR and
//!   LARP_CACHE_DIR (launcher/src-tauri/src/config.rs); without LARP_DATA_DIR it would keep its
//!   saves in the game folder's own data\, so Ocaso points them at VODKA's folder.
//!
//! Every download is checked against the SHA-256 GitHub publishes for it. Ocaso never deletes a
//! port's folder: removing one only takes it off the list; an updated exe keeps the old one as a
//! .bak beside it.

use crate::util::{decode_text, err, is_larp_root, LauncherConfig, Paths, Res, TITLE_EXE};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// One install, as stored in launcher.json.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Port {
    pub id: String,
    /// "larpcity", "revictory", "darner" or "vodka".
    pub kind: String,
    /// The name the player sees ("LarpCity 1.3", "LarpCity pruebas"...).
    pub name: String,
    pub root: String,
    pub added: String,
    /// The release tag Ocaso installed (ReVIctory, Darner); empty when it came from disk.
    pub version: String,
    /// ReVIctory, Darner and VODKA: the game folder it is started with.
    pub game_dir: String,
}

/// A kind of port Ocaso knows.
#[derive(Clone, Serialize)]
pub struct PortKind {
    pub kind: &'static str,
    pub name: &'static str,
    pub repo: &'static str,
    pub about: &'static str,
    /// Who it suits best, in plain words.
    pub best_for: &'static str,
    /// What to know before using it; empty when nothing.
    pub warn: &'static str,
    /// "install": Ocaso downloads it whole.
    pub how: &'static str,
    /// The release file Ocaso downloads ("" for LarpCity, whose zip is picked by its updater).
    pub asset: &'static str,
    /// Ocaso manages its settings (only LarpCity).
    pub managed: bool,
}

pub const KINDS: &[PortKind] = &[
    PortKind {
        kind: "vodka",
        name: "VODKA",
        repo: "skuza-oss/vodka",
        about: "Una versión de LarpCity hecha para sacar más fps. Ocaso lo instala aparte, le pone lo que necesita y lo juegas desde «jugar», como LarpCity: gráficos, partidas y copias incluidos. Muy activo: a veces varias versiones al día.",
        best_for: "Recomendado: el que mejor va. Para gráficas NVIDIA GeForce RTX; no vale para AMD ni Intel.",
        warn: "Sus partidas y su caché de shaders van aparte de las de LarpCity: la primera partida tarda de 30 a 60 minutos en prepararla, y tu LarpCity no se toca. Tus partidas de LarpCity se pasan desde «traer partida». El co-op y los controles de Ocaso son solo para LarpCity.",
        how: "install",
        asset: "vodka-win64.zip",
        managed: true,
    },
    PortKind {
        kind: "larpcity",
        name: "LarpCity",
        repo: "larpcity/larp",
        about: "El más usado (más de 15.000 estrellas en GitHub). Ocaso lo controla del todo: gráficos, controles, mods, partidas y co-op.",
        best_for: "El original y el más usado. Para gráficas AMD o Intel, y para jugar en co-op.",
        warn: "",
        how: "install",
        asset: "",
        managed: true,
    },
    PortKind {
        kind: "revictory",
        name: "ReVIctory",
        repo: "ReTerryDavis/ReVIctory",
        about: "Un solo programa con su propio menú, que prepara los gráficos y aplica ajustes según tu gráfica. Ocaso lo instala aparte y lo abre con tu juego.",
        best_for: "Pensado sobre todo para gráficas AMD Radeon RX 7000 y 9000.",
        warn: "En NVIDIA está aún en pruebas. Pide 32 GB de RAM y un archivo de paginación grande. Sus partidas van aparte de las de LarpCity.",
        how: "install",
        asset: "victory.exe",
        managed: false,
    },
    PortKind {
        kind: "darner",
        name: "Darner",
        repo: "tyr0nsur/Darner",
        about: "Un solo programa, muy activo (versiones nuevas casi a diario), con su propio menú dentro del juego (F1). Ocaso lo instala aparte y lo abre con tu juego.",
        best_for: "Para probar sus mejoras de rendimiento, con NVIDIA o AMD.",
        warn: "Necesita el Visual C++ 2015-2022 x64 de Microsoft. La primera vez te ofrece en su ventana descargar los archivos de DLSS o FSR: contesta Y. Sus partidas van aparte de las de LarpCity.",
        how: "install",
        asset: "darner.exe",
        managed: false,
    },
];

/// The program inside VODKA's zip that Ocaso starts.
const VODKA_LAUNCHER: &str = "vodka-launcher.exe";

/// Ports shipped as a zip (VODKA) rather than one exe.
fn is_zip(k: &PortKind) -> bool {
    k.asset.to_lowercase().ends_with(".zip")
}

/// The file Ocaso starts for a kind once installed in `folder`.
fn main_file(k: &PortKind, folder: &Path) -> PathBuf {
    if k.kind == "vodka" { folder.join(VODKA_LAUNCHER) } else { folder.join(k.asset) }
}

pub fn kind_info(kind: &str) -> Option<&'static PortKind> {
    KINDS.iter().find(|k| k.kind == kind)
}

/// A port with what Ocaso found on disk.
#[derive(Clone, Serialize)]
pub struct PortView {
    #[serde(flatten)]
    pub port: Port,
    pub active: bool,
    pub ok: bool,
    pub error: String,
    /// The version on disk (LarpCity reads BUILD.txt; the others, what Ocaso installed).
    pub installed: String,
    pub game_ok: bool,
    pub managed: bool,
    /// An older Darner package started with its own series-s.cmd / series-x.cmd and configure.cmd.
    pub scripted: bool,
    /// A LarpCity that does not know where the game is yet: Ocaso's setup finishes it.
    pub needs_setup: bool,
    /// LarpCity only: its shader cache has been started (cache\pipelines has files).
    pub has_cache: bool,
    /// The drive the port or its game is on, when that drive is not there now ("D").
    pub missing_drive: String,
}

/// The program a port starts, for the ones Ocaso does not manage.
fn exe_of(p: &Port) -> PathBuf {
    let root = Path::new(&p.root);
    match p.kind.as_str() {
        "darner" if is_darner_package(root) => root.join("bin").join("darner.exe"),
        "darner" => root.join("darner.exe"),
        "revictory" => root.join("victory.exe"),
        "vodka" => root.join("vodka.exe"),
        _ => root.join("bin").join("larp.exe"),
    }
}

/// Darner's older full package: bin/darner.exe with its own launch scripts.
fn is_darner_package(root: &Path) -> bool {
    root.join("bin").join("darner.exe").is_file() && (root.join("series-s.cmd").is_file() || root.join("series-x.cmd").is_file())
}

fn darner_game_dir(root: &Path) -> Option<PathBuf> {
    let raw = fs::read(root.join("game-dir.txt")).ok()?;
    let line = decode_text(&raw).lines().next().unwrap_or("").trim().trim_matches('"').to_string();
    (!line.is_empty()).then(|| PathBuf::from(line))
}

fn game_dir_of(p: &Port) -> Option<PathBuf> {
    match p.kind.as_str() {
        "darner" if is_darner_package(Path::new(&p.root)) => darner_game_dir(Path::new(&p.root)),
        "darner" | "revictory" => (!p.game_dir.is_empty()).then(|| PathBuf::from(&p.game_dir)),
        // Ocaso 2.1.7 kept VODKA's game in its own list; "jugar" reads game-dir.txt like LarpCity's.
        // Written once from the list, so a VODKA added then plays without asking again.
        "vodka" => {
            let root = Path::new(&p.root);
            if !root.join("game-dir.txt").is_file() && Path::new(&p.game_dir).join(TITLE_EXE).is_file() {
                let _ = crate::setup::write_game_dir(root, &p.game_dir);
            }
            Paths::new(&p.root).ok()?.game_dir().ok()
        }
        _ => Paths::new(&p.root).ok()?.game_dir().ok(),
    }
}

pub fn view(cfg: &LauncherConfig) -> Vec<PortView> {
    cfg.ports
        .iter()
        .map(|p| {
            let managed = matches!(p.kind.as_str(), "larpcity" | "vodka");
            let scripted = p.kind == "darner" && is_darner_package(Path::new(&p.root));
            let mut v = PortView { port: p.clone(), active: p.id == cfg.active_port, ok: false, error: String::new(), installed: p.version.clone(), game_ok: false, managed, scripted, needs_setup: false, has_cache: false, missing_drive: String::new() };
            // A disk unplugged or asleep: say so, instead of «falta configurar» or «no encuentro».
            if let Some(d) = crate::util::missing_drive(Path::new(&p.root)) {
                v.missing_drive = d.clone();
                v.error = format!("no encuentro el disco {d}: conéctalo o enciéndelo y vuelve aquí");
                return v;
            }
            if managed {
                v.has_cache = crate::util::cache_built(Path::new(&p.root));
                match Paths::new(&p.root) {
                    Ok(paths) => {
                        v.ok = true;
                        if !paths.vodka {
                            let (line, _) = crate::system::build_info(&paths);
                            v.installed = crate::system::version_of(&line);
                        }
                    }
                    Err(_) if exe_of(p).is_file() => v.error = "falta configurarlo: decirle dónde está el juego".into(),
                    Err(e) => v.error = e,
                }
            } else if exe_of(p).is_file() {
                v.ok = true;
            } else {
                v.error = format!("no encuentro {} en {}", exe_of(p).file_name().unwrap_or_default().to_string_lossy(), p.root);
            }
            if let Some(d) = game_dir_of(p) {
                v.port.game_dir = d.to_string_lossy().into_owned();
                v.game_ok = d.join(TITLE_EXE).is_file();
                if !v.game_ok {
                    if let Some(drive) = crate::util::missing_drive(&d) {
                        // The game's disk is away: nothing to set up, it only has to come back.
                        v.missing_drive = drive.clone();
                        v.error = format!("el juego está en el disco {drive} y no lo encuentro: conéctalo o enciéndelo y vuelve aquí");
                        v.ok = false;
                        return v;
                    }
                }
            }
            v.needs_setup = managed && exe_of(p).is_file() && (!v.game_ok || (p.kind == "vodka" && !crate::vodka::present(Path::new(&p.root))));
            if p.kind == "vodka" && v.game_ok && v.needs_setup {
                v.error = "le faltan componentes (Direct3D 12, DLSS...): pulsa «configurar»".into();
            }
            v
        })
        .collect()
}

/// What kind of port lives in `dir` (or in its Larp / Darner / ReVIctory subfolder), and its root.
pub fn kind_of(dir: &Path) -> Option<(&'static str, PathBuf)> {
    let is_darner = |d: &Path| is_darner_package(d) || d.join("darner.exe").is_file();
    let is_victory = |d: &Path| d.join("victory.exe").is_file();
    let is_vodka = |d: &Path| d.join(VODKA_LAUNCHER).is_file();
    if let Some(r) = crate::update::find_larp(dir) {
        return Some(("larpcity", r));
    }
    for d in [dir.to_path_buf(), dir.join("Darner"), dir.join("ReVIctory"), dir.join("VODKA")] {
        if is_vodka(&d) {
            return Some(("vodka", d));
        }
        if is_darner(&d) {
            return Some(("darner", d));
        }
        if is_victory(&d) {
            return Some(("revictory", d));
        }
    }
    None
}

fn new_id(cfg: &LauncherConfig, kind: &str) -> String {
    (1..).map(|n| format!("{kind}-{n}")).find(|id| !cfg.ports.iter().any(|p| &p.id == id)).unwrap()
}

fn same_path(a: &str, b: &Path) -> bool {
    let norm = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().to_lowercase();
    norm(Path::new(a)) == norm(b)
}

/// Adds a port folder (LarpCity, Darner or ReVIctory; the folder itself or one that contains it).
/// If it is already on the list, returns that port instead of adding it twice.
pub fn add(cfg: &mut LauncherConfig, folder: &str, name: Option<String>) -> Res<Port> {
    let (kind, root) = kind_of(Path::new(folder.trim().trim_matches('"')))
        .ok_or_else(|| format!("en {folder} no hay un port que Ocaso conozca (busco bin\\larp.exe, bin\\darner.exe, victory.exe o vodka-launcher.exe)"))?;
    add_found(cfg, kind, &root, name, String::new())
}

fn add_found(cfg: &mut LauncherConfig, kind: &str, root: &Path, name: Option<String>, version: String) -> Res<Port> {
    if let Some(p) = cfg.ports.iter().find(|p| same_path(&p.root, root)) {
        return Ok(p.clone());
    }
    let label = kind_info(kind).map(|k| k.name).unwrap_or("Port");
    let version = if kind == "larpcity" {
        Paths::new(&root.to_string_lossy()).ok().map(|p| crate::system::version_of(&crate::system::build_info(&p).0)).unwrap_or_default()
    } else {
        version
    };
    let name = name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| {
        if version.is_empty() { label.to_string() } else { format!("{label} {version}") }
    });
    // A new ReVIctory or Darner starts with the game folder the active LarpCity already uses.
    let game_dir = if kind == "revictory" || (kind == "darner" && !is_darner_package(root)) {
        Paths::new(&cfg.larp_root).ok().and_then(|p| p.game_dir().ok()).filter(|d| d.join(TITLE_EXE).is_file()).map(|d| d.to_string_lossy().into_owned()).unwrap_or_default()
    } else {
        String::new()
    };
    let port = Port {
        id: new_id(cfg, kind),
        kind: kind.into(),
        name: name.trim().chars().take(60).collect(),
        root: root.to_string_lossy().into_owned(),
        added: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
        version: if kind == "larpcity" { String::new() } else { version },
        game_dir,
    };
    cfg.ports.push(port.clone());
    // A LarpCity without game-dir.txt yet is listed but not picked: Ocaso's setup does that.
    if cfg.active_port.is_empty() && kind == "larpcity" && is_larp_root(root) {
        activate(cfg, &port.id)?;
    }
    Ok(port)
}

pub fn activate(cfg: &mut LauncherConfig, id: &str) -> Res<()> {
    let p = cfg.ports.iter().find(|p| p.id == id).ok_or("ese port ya no está en la lista")?.clone();
    if !matches!(p.kind.as_str(), "larpcity" | "vodka") {
        return Err(format!("{} se abre con su propio menú: pulsa «abrir» en su tarjeta", p.name));
    }
    if !crate::util::is_game_root(Path::new(&p.root)) {
        return Err(format!("{} ya no está en {}: vuelve a añadirlo desde su carpeta nueva", p.name, p.root));
    }
    cfg.active_port = p.id;
    cfg.larp_root = p.root;
    Ok(())
}

/// Takes a port off the list. Its folder stays as it is.
pub fn remove(cfg: &mut LauncherConfig, id: &str) -> Res<()> {
    let before = cfg.ports.len();
    cfg.ports.retain(|p| p.id != id);
    if cfg.ports.len() == before {
        return Err("ese port ya no está en la lista".into());
    }
    if cfg.active_port == id {
        cfg.active_port.clear();
        cfg.larp_root.clear();
        let next = cfg.ports.iter().find(|p| matches!(p.kind.as_str(), "larpcity" | "vodka") && crate::util::is_game_root(Path::new(&p.root))).map(|p| p.id.clone());
        if let Some(n) = next {
            activate(cfg, &n)?;
        }
    }
    Ok(())
}

pub fn rename(cfg: &mut LauncherConfig, id: &str, name: &str) -> Res<()> {
    let name: String = name.trim().chars().take(60).collect();
    if name.is_empty() {
        return Err("el nombre no puede quedar vacío".into());
    }
    let p = cfg.ports.iter_mut().find(|p| p.id == id).ok_or("ese port ya no está en la lista")?;
    p.name = name;
    Ok(())
}

/// Keeps the list and `larp_root` in step: an older launcher.json only had `larp_root`, and the
/// active port may have been removed by hand.
pub fn normalize(cfg: &mut LauncherConfig) {
    for p in cfg.ports.iter_mut().filter(|p| p.kind.is_empty()) {
        p.kind = "larpcity".into();
    }
    cfg.ports.retain(|p| kind_info(&p.kind).is_some());
    if cfg.ports.is_empty() && !cfg.larp_root.is_empty() && is_larp_root(Path::new(&cfg.larp_root)) {
        let root = cfg.larp_root.clone();
        let _ = add(cfg, &root, None);
    }
    if !cfg.ports.iter().any(|p| p.id == cfg.active_port) {
        cfg.active_port.clear();
        if let Some(p) = cfg.ports.iter().find(|p| same_path(&p.root, Path::new(&cfg.larp_root))).map(|p| p.id.clone()) {
            cfg.active_port = p;
        } else if let Some(p) = cfg.ports.iter().find(|p| p.kind == "larpcity").map(|p| p.id.clone()) {
            let _ = activate(cfg, &p);
        }
    }
    if let Some(p) = cfg.ports.iter().find(|p| p.id == cfg.active_port) {
        cfg.larp_root = p.root.clone();
    }
}

// ---------- finding things on disk ----------

/// Folders worth looking in: the user's usual places, then the top of every fixed drive.
fn search_roots() -> Vec<PathBuf> {
    let mut v = vec![];
    if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        for sub in ["Downloads", "Desktop", "Documents", "Games", "Juegos"] {
            v.push(home.join(sub));
        }
        v.push(home);
    }
    for letter in b'C'..=b'Z' {
        let d = PathBuf::from(format!("{}:\\", letter as char));
        // Only this PC's own disks: a network drive whose server is off (a NAS) makes Windows wait
        // a long time on every look, and the search would never end.
        if local_disk(&d) && d.is_dir() {
            v.push(d);
        }
    }
    v
}

#[cfg(windows)]
fn local_disk(d: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    let w: Vec<u16> = d.as_os_str().encode_wide().chain(Some(0)).collect();
    // DRIVE_FIXED: a disk inside the PC (or a USB disk Windows treats as one)
    unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(w.as_ptr()) == 3 }
}

#[cfg(not(windows))]
fn local_disk(_: &Path) -> bool {
    true
}

const SKIP: &[&str] = &["windows", "program files", "program files (x86)", "programdata", "$recycle.bin", "system volume information", "appdata", "node_modules", ".git", "cache"];

/// Walks `dir` up to `depth` levels, calling `hit` on every folder; stops a branch when `hit` says so.
fn walk(dir: &Path, depth: u32, budget: &mut u32, hit: &mut impl FnMut(&Path) -> bool) {
    if *budget == 0 {
        return;
    }
    *budget -= 1;
    if hit(dir) || depth == 0 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let Ok(ft) = e.file_type() else { continue };
        if !ft.is_dir() || ft.is_symlink() {
            continue;
        }
        let name = e.file_name().to_string_lossy().to_lowercase();
        if SKIP.contains(&name.as_str()) || name.starts_with('.') {
            continue;
        }
        walk(&e.path(), depth - 1, budget, hit);
    }
}

/// A port folder found on disk.
#[derive(Clone, Serialize)]
pub struct Found {
    pub kind: &'static str,
    pub path: String,
}

/// Port folders (LarpCity, Darner, ReVIctory) on this PC that are not on the list yet.
pub fn detect(cfg: &LauncherConfig) -> Vec<Found> {
    let mut found: Vec<(&'static str, PathBuf)> = vec![];
    let mut budget = 6000;
    for r in search_roots() {
        walk(&r, 3, &mut budget, &mut |d| {
            let kind = if is_larp_root(d) {
                Some("larpcity")
            } else if is_darner_package(d) || d.join("darner.exe").is_file() {
                Some("darner")
            } else if d.join("victory.exe").is_file() {
                Some("revictory")
            } else if d.join(VODKA_LAUNCHER).is_file() {
                Some("vodka")
            } else {
                None
            };
            match kind {
                Some(k) => {
                    found.push((k, d.to_path_buf()));
                    true
                }
                None => false,
            }
        });
    }
    found.sort();
    found.dedup();
    found
        .into_iter()
        .filter(|(_, f)| !cfg.ports.iter().any(|p| same_path(&p.root, f)))
        .map(|(kind, f)| Found { kind, path: f.to_string_lossy().into_owned() })
        .collect()
}

/// Folders that hold the game's executable.
pub fn find_game() -> Vec<String> {
    let mut found: Vec<PathBuf> = vec![];
    let mut budget = 6000;
    for r in search_roots() {
        walk(&r, 3, &mut budget, &mut |d| {
            if d.join(TITLE_EXE).is_file() {
                found.push(d.to_path_buf());
                true
            } else {
                false
            }
        });
    }
    found.sort();
    found.dedup();
    found.into_iter().map(|f| f.to_string_lossy().into_owned()).collect()
}

/// Writes game-dir.txt the way LarpCity's configure.ps1 does, after checking the folder (setup.rs).
pub fn set_game_dir(paths: &Paths, dir: &str) -> Res<String> {
    crate::setup::write_game_dir(&paths.root, dir)
}

// ---------- the catalogue: what each port has published, read live from GitHub ----------

#[derive(Clone, Serialize)]
pub struct Offer {
    #[serde(flatten)]
    pub kind: PortKind,
    pub latest: String,
    pub published: String,
    pub size: u64,
    pub page: String,
    /// Why the latest version could not be read (no connection, no release...).
    pub error: String,
}

pub fn catalog() -> Vec<Offer> {
    KINDS
        .iter()
        .map(|k| {
            let mut o = Offer { kind: k.clone(), latest: String::new(), published: String::new(), size: 0, page: format!("https://github.com/{}", k.repo), error: String::new() };
            if k.kind == "larpcity" {
                match crate::update::latest_release("") {
                    Ok(i) => {
                        o.latest = i.latest;
                        o.published = i.published;
                        o.size = i.asset.map(|a| a.size).unwrap_or(0);
                        o.page = i.url;
                    }
                    Err(e) => o.error = e,
                }
            } else {
                match crate::update::github_latest(k.repo) {
                    Ok(r) => {
                        o.latest = r.tag_name;
                        o.published = r.published_at.unwrap_or_default().chars().take(10).collect();
                        o.size = r.assets.iter().find(|a| a.name.eq_ignore_ascii_case(k.asset)).map(|a| a.size).unwrap_or(0);
                        o.page = r.html_url;
                    }
                    Err(e) => o.error = e,
                }
            }
            o
        })
        .collect()
}

fn release_file(k: &PortKind) -> Res<(String, crate::update::Asset)> {
    let rel = crate::update::github_latest(k.repo).map_err(|e| format!("{}: {e}", k.name))?;
    let asset = rel
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(k.asset))
        .cloned()
        .ok_or_else(|| format!("la última versión de {} no trae {}", k.name, k.asset))?;
    Ok((rel.tag_name, asset))
}

/// Installs ReVIctory or Darner in a folder of its own inside `parent`. Returns the folder and the version installed; the
/// caller adds it to the list with `add_installed`.
pub fn install_exe(kind: &str, parent: &Path, progress: impl Fn(u64, u64, &str)) -> Res<(PathBuf, String)> {
    let k = kind_info(kind).ok_or("no conozco ese port")?;
    if k.asset.is_empty() {
        return Err(format!("{} se instala con su propio botón", k.name));
    }
    crate::util::ensure_no_port_running("instalar un port")?;
    let folder = parent.join(k.name);
    let exe = main_file(k, &folder);
    if exe.exists() {
        return Err(format!("ya hay un {} en {}: añádelo con «ya lo tengo»", k.name, folder.display()));
    }
    let (tag, asset) = release_file(k)?;
    fs::create_dir_all(&folder).map_err(err("crear la carpeta"))?;
    if is_zip(k) {
        let zip = folder.join(&asset.name);
        crate::update::download_checked(&asset, k.repo, &zip, &progress)?;
        progress(asset.size, asset.size, "descomprimiendo");
        let unpacked = crate::update::extract(&zip, &folder);
        let _ = fs::remove_file(&zip);
        unpacked?;
        if !exe.is_file() {
            return Err(format!("el zip de {} no trae {}", k.name, exe.file_name().unwrap_or_default().to_string_lossy()));
        }
    } else {
        crate::update::download_checked(&asset, k.repo, &exe, &progress)?;
    }
    progress(asset.size, asset.size, "listo");
    Ok((folder, tag))
}

pub fn add_installed(cfg: &mut LauncherConfig, kind: &str, folder: &Path, version: String) -> Res<Port> {
    add_found(cfg, kind, folder, None, version)
}

/// Brings a ReVIctory or Darner port to its latest release. The old exe stays beside it as
/// `<name>.<version or date>.bak`, so going back is a rename. Returns the new version (None when
/// it was already the latest) and a line for the player; the caller stores the version.
pub fn update_exe(p: &Port, progress: impl Fn(u64, u64, &str)) -> Res<(Option<String>, String)> {
    let p = p.clone();
    let k = kind_info(&p.kind).ok_or("no conozco ese port")?;
    if k.asset.is_empty() {
        return Err("LarpCity se actualiza desde «actualizar LarpCity»".into());
    }
    crate::util::ensure_no_port_running("actualizar un port")?;
    let exe = exe_of(&p);
    if !exe.is_file() {
        return Err(format!("no encuentro {}", exe.display()));
    }
    let (tag, asset) = release_file(k)?;
    if tag == p.version {
        return Ok((None, format!("{} ya está en la última versión ({tag}).", p.name)));
    }
    if is_zip(k) {
        return update_zip(&p, k, &tag, &asset, &progress);
    }
    let new = exe.with_extension("new");
    crate::update::download_checked(&asset, k.repo, &new, &progress)?;
    let old_label = if p.version.is_empty() { chrono::Local::now().format("%Y%m%d-%H%M").to_string() } else { p.version.clone() };
    let bak = exe.with_file_name(format!("{}.{old_label}.bak", exe.file_name().unwrap_or_default().to_string_lossy()));
    fs::rename(&exe, &bak).map_err(err("apartar la versión anterior"))?;
    if let Err(e) = fs::rename(&new, &exe) {
        let _ = fs::rename(&bak, &exe);
        return Err(format!("no se pudo poner la versión nueva: {e}"));
    }
    progress(asset.size, asset.size, "listo");
    let line = format!("{} actualizado a {tag}. La versión anterior queda como {}.", p.name, bak.file_name().unwrap_or_default().to_string_lossy());
    Ok((Some(tag), line))
}

/// A zip port (VODKA) to a new release. The zip is unpacked beside the install first; then every
/// file and folder it brings replaces the one there, and what it replaced is kept in
/// `version-anterior-<old>`, so going back is moving those back. Folders the zip does not bring
/// (its saves, cache, settings, mods) are never touched. Its own launcher must be closed.
fn update_zip(p: &Port, k: &PortKind, tag: &str, asset: &crate::update::Asset, progress: &impl Fn(u64, u64, &str)) -> Res<(Option<String>, String)> {
    if let Some(n) = crate::util::running_named(&["vodka.exe", "vodka-launcher.exe"]) {
        return Err(format!("{} está abierto ({n}): ciérralo antes de actualizarlo", p.name));
    }
    let root = PathBuf::from(&p.root);
    let staging = root.join(format!(".ocaso-nueva-{}", tag.replace(|c: char| !c.is_ascii_alphanumeric() && c != '.', "-")));
    if staging.exists() {
        fs::remove_dir_all(&staging).map_err(err("limpiar una descarga anterior a medias"))?;
    }
    fs::create_dir_all(&staging).map_err(err("crear la carpeta de la descarga"))?;
    let zip = staging.join(&asset.name);
    crate::update::download_checked(asset, k.repo, &zip, progress)?;
    progress(asset.size, asset.size, "descomprimiendo");
    let fresh = staging.join("nuevo");
    crate::update::extract(&zip, &fresh)?;
    if !fresh.join(VODKA_LAUNCHER).is_file() {
        let _ = fs::remove_dir_all(&staging);
        return Err(format!("el zip nuevo de {} no trae {VODKA_LAUNCHER}: no cambio nada", p.name));
    }
    let old_label = if p.version.is_empty() { chrono::Local::now().format("%Y%m%d-%H%M").to_string() } else { p.version.clone() };
    let old = root.join(format!("version-anterior-{old_label}"));
    let mut moved: Vec<(PathBuf, PathBuf)> = vec![];
    let mut placed: Vec<PathBuf> = vec![];
    let result = (|| -> Res<()> {
        for e in fs::read_dir(&fresh).map_err(err("leer la versión nueva"))?.flatten() {
            let name = e.file_name();
            // The player's things are never replaced, even if a release ever ships one.
            const KEEP: &[&str] = &["data", "cache", "mods", "logs", "settings.ini", "launcher-config.json", "bindings.ini"];
            if KEEP.contains(&name.to_string_lossy().to_lowercase().as_str()) {
                continue;
            }
            let here = root.join(&name);
            if here.exists() {
                fs::create_dir_all(&old).map_err(err("apartar la versión anterior"))?;
                let aside = old.join(&name);
                fs::rename(&here, &aside).map_err(err("apartar la versión anterior"))?;
                moved.push((aside, here.clone()));
            }
            fs::rename(e.path(), &here).map_err(err("poner la versión nueva"))?;
            placed.push(here);
        }
        Ok(())
    })();
    if let Err(e) = result {
        // Put back exactly what was there.
        for f in &placed {
            let _ = if f.is_dir() { fs::remove_dir_all(f) } else { fs::remove_file(f) };
        }
        for (aside, here) in moved.iter().rev() {
            let _ = fs::rename(aside, here);
        }
        let _ = fs::remove_dir_all(&staging);
        return Err(format!("no se pudo actualizar {}, queda como estaba: {e}", p.name));
    }
    let _ = fs::remove_dir_all(&staging);
    progress(asset.size, asset.size, "listo");
    Ok((Some(tag.to_string()), format!("{} actualizado a {tag}. Lo que cambió queda en {}.", p.name, old.file_name().unwrap_or_default().to_string_lossy())))
}

/// Starts a port Ocaso does not manage, with its own launcher: ReVIctory's victory.exe (told where
/// the game is) or Darner's series-s.cmd / series-x.cmd.
pub fn open_port(cfg: &LauncherConfig, id: &str) -> Res<String> {
    let p = cfg.ports.iter().find(|p| p.id == id).ok_or("ese port ya no está en la lista")?.clone();
    crate::util::ensure_no_port_running("abrir otro port")?;
    let root = PathBuf::from(&p.root);
    match p.kind.as_str() {
        "darner" if is_darner_package(&root) => {
            if darner_game_dir(&root).is_none() {
                return Err("Darner aún no sabe dónde está el juego: pulsa «elegir el juego» en su tarjeta".into());
            }
            let script = if cfg.console == "x" { "series-x.cmd" } else { "series-s.cmd" };
            if !root.join(script).is_file() {
                return Err(format!("no encuentro {script} en {}", root.display()));
            }
            start_script(&root, script)?;
            Ok(format!("Darner abierto con {script} (Xbox Series {}).", cfg.console.to_uppercase()))
        }
        "vodka" => {
            if crate::util::running_named(&[VODKA_LAUNCHER]).is_some() {
                return Ok("VODKA ya está abierto: búscalo en la barra de tareas.".into());
            }
            let game = PathBuf::from(&p.game_dir);
            let mut c = std::process::Command::new(exe_of(&p));
            c.current_dir(&root);
            // Read only on its first start; later its own settings win. Its saves and cache stay in
            // its folder: never the game folder's data\ (its default) nor LarpCity's cache.
            c.env("LARP_DATA_DIR", root.join("data")).env("LARP_CACHE_DIR", root.join("cache"));
            let known = !p.game_dir.is_empty() && game.join(TITLE_EXE).is_file();
            if known {
                c.env("LARP_GAME_DIR", &game);
            }
            c.spawn().map_err(err("abrir VODKA"))?;
            Ok(if known {
                format!("VODKA abierto con su propio programa. Si te pide el juego, es {}. Su primera partida prepara su caché: de 30 a 60 minutos.", game.display())
            } else {
                "VODKA abierto con su propio programa: dile ahí dónde está el juego. Su primera partida prepara su caché: de 30 a 60 minutos.".into()
            })
        }
        "revictory" | "darner" => {
            let game = PathBuf::from(&p.game_dir);
            if p.game_dir.is_empty() || !game.join(TITLE_EXE).is_file() {
                return Err(format!("dile a {} dónde está el juego: pulsa «carpeta del juego» en su tarjeta", p.name));
            }
            // Darner started bare opens a console of its own, which stays open to show any error.
            let var = if p.kind == "darner" { "DARNER_GAME_DIR" } else { "VICTORY_GAME_DIR" };
            std::process::Command::new(exe_of(&p)).current_dir(&root).env(var, &game).spawn().map_err(err("abrir el port"))?;
            Ok(if p.kind == "darner" {
                "Darner abierto. La primera vez prepara los gráficos y puede ofrecerte descargar DLSS o FSR en su ventana: contesta Y.".into()
            } else {
                "ReVIctory abierto con su propio menú.".into()
            })
        }
        _ => Err("LarpCity se juega desde «jugar»".into()),
    }
}

/// Runs a port's own .cmd in its own console window, as a double-click would.
fn start_script(root: &Path, script: &str) -> Res<()> {
    let mut c = crate::util::hidden_command("cmd");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.raw_arg(format!("/c start \"Darner\" \"{script}\""));
    }
    c.current_dir(root).spawn().map_err(err(&format!("abrir {script}")))?;
    Ok(())
}

/// Where the game is, for a port Ocaso does not manage. ReVIctory keeps it in Ocaso's list;
/// Darner runs its own configure.cmd, which asks for the folder and writes its game-dir.txt.
pub fn port_game_dir(cfg: &mut LauncherConfig, id: &str, dir: Option<String>) -> Res<String> {
    let p = cfg.ports.iter().find(|p| p.id == id).ok_or("ese port ya no está en la lista")?.clone();
    match p.kind.as_str() {
        "revictory" | "darner" if !is_darner_package(Path::new(&p.root)) => {
            let dir = PathBuf::from(dir.unwrap_or_default().trim().trim_matches('"'));
            if !dir.join(TITLE_EXE).is_file() {
                return Err(format!("en {} no está {TITLE_EXE}: elige la carpeta del juego", dir.display()));
            }
            let d = dir.to_string_lossy().into_owned();
            if let Some(q) = cfg.ports.iter_mut().find(|q| q.id == id) {
                q.game_dir = d.clone();
            }
            Ok(format!("{} usará el juego de {d}.", p.name))
        }
        "darner" => {
            let root = PathBuf::from(&p.root);
            if !root.join("configure.cmd").is_file() {
                return Err("no encuentro configure.cmd en la carpeta de Darner".into());
            }
            start_script(&root, "configure.cmd")?;
            Ok("Se abre el configurador de Darner: elige ahí la carpeta del juego.".into())
        }
        _ => Err(format!("la carpeta del juego de {} se cambia con «configurar» en su tarjeta", p.name)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The real VODKA release: installed from GitHub into a test folder, found, then updated over a
    /// pretend older version. The player's folders (data, cache, settings.ini) must come through
    /// untouched and what the update replaced must be kept aside.
    #[test]
    #[ignore = "downloads VODKA from GitHub (17 MB, twice)"]
    fn real_vodka_install_and_update() {
        let base = std::env::temp_dir().join(format!("ocaso-vodka-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let (folder, tag) = install_exe("vodka", &base, |_, _, _| ()).unwrap();
        println!("instalado {tag} en {}", folder.display());
        assert!(folder.join(VODKA_LAUNCHER).is_file() && folder.join("vodka.exe").is_file());
        assert!(!folder.join("vodka-win64.zip").exists(), "the zip is not left behind");
        assert_eq!(kind_of(&base).map(|(k, _)| k), Some("vodka"));
        assert!(install_exe("vodka", &base, |_, _, _| ()).is_err(), "never installs over itself");

        let mut cfg = LauncherConfig::default();
        let port = add_installed(&mut cfg, "vodka", &folder, "v0.0.1".into()).unwrap();
        fs::create_dir_all(folder.join("data").join("7952987A")).unwrap();
        fs::write(folder.join("data").join("7952987A").join("mi-partida"), b"partida").unwrap();
        fs::create_dir_all(folder.join("cache").join("pipelines")).unwrap();
        fs::write(folder.join("cache").join("pipelines").join("p0"), b"cache").unwrap();
        fs::write(folder.join("settings.ini"), b"upscaler = dlss").unwrap();
        fs::write(folder.join("vodka.exe"), b"vieja").unwrap();

        let (new, line) = update_exe(&port, |_, _, _| ()).unwrap();
        println!("{line}");
        assert_eq!(new.as_deref(), Some(tag.as_str()));
        assert_ne!(fs::read(folder.join("vodka.exe")).unwrap(), b"vieja", "the new vodka.exe is in place");
        assert_eq!(fs::read(folder.join("version-anterior-v0.0.1").join("vodka.exe")).unwrap(), b"vieja", "the old one is kept");
        assert_eq!(fs::read(folder.join("data").join("7952987A").join("mi-partida")).unwrap(), b"partida");
        assert_eq!(fs::read(folder.join("cache").join("pipelines").join("p0")).unwrap(), b"cache");
        assert_eq!(fs::read(folder.join("settings.ini")).unwrap(), b"upscaler = dlss");
        assert!(!fs::read_dir(&folder).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with(".ocaso-nueva")), "no download left over");
        let v = view(&cfg);
        assert!(v[0].ok, "{}", v[0].error);
        let _ = fs::remove_dir_all(&base);
    }

    fn fake_larp(dir: &Path) {
        fs::create_dir_all(dir.join("bin")).unwrap();
        fs::write(dir.join("bin").join("larp.exe"), b"MZ").unwrap();
        fs::create_dir_all(dir.join("data")).unwrap();
    }

    #[test]
    fn add_activate_remove_keep_root_in_step() {
        let base = std::env::temp_dir().join(format!("ocaso-ports-{}", std::process::id()));
        let a = base.join("a").join("Larp");
        let b = base.join("b");
        fake_larp(&a);
        fake_larp(&b);
        let mut cfg = LauncherConfig::default();
        let pa = add(&mut cfg, &base.join("a").to_string_lossy(), None).unwrap();
        assert_eq!(cfg.active_port, pa.id, "the first port becomes the active one");
        assert_eq!(cfg.larp_root, a.to_string_lossy());
        let again = add(&mut cfg, &a.to_string_lossy(), None).unwrap();
        assert_eq!(again.id, pa.id, "no duplicates");
        let pb = add(&mut cfg, &b.to_string_lossy(), Some("pruebas".into())).unwrap();
        assert_eq!(cfg.ports.len(), 2);
        activate(&mut cfg, &pb.id).unwrap();
        assert_eq!(cfg.larp_root, b.to_string_lossy());
        remove(&mut cfg, &pb.id).unwrap();
        assert_eq!(cfg.active_port, pa.id, "removing the active one falls back to another");
        assert!(b.join("bin").join("larp.exe").is_file(), "the folder is never deleted");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn other_ports_are_listed_but_never_active() {
        let base = std::env::temp_dir().join(format!("ocaso-ports-kinds-{}", std::process::id()));
        let larp = base.join("Larp");
        let darner = base.join("Darner");
        let victory = base.join("ReVIctory");
        fake_larp(&larp);
        fs::create_dir_all(&darner).unwrap();
        fs::write(darner.join("darner.exe"), b"MZ").unwrap();
        fs::create_dir_all(&victory).unwrap();
        fs::write(victory.join("victory.exe"), b"MZ").unwrap();
        let mut cfg = LauncherConfig::default();
        let d = add(&mut cfg, &darner.to_string_lossy(), None).unwrap();
        assert_eq!(d.kind, "darner");
        assert!(cfg.active_port.is_empty(), "only LarpCity can be the active port");
        assert!(activate(&mut cfg, &d.id).is_err());
        let v = add(&mut cfg, &base.to_string_lossy(), None).unwrap();
        assert_eq!(v.kind, "larpcity", "a folder holding a Larp folder is LarpCity first");
        let r = add(&mut cfg, &victory.to_string_lossy(), None).unwrap();
        assert_eq!(r.kind, "revictory");
        assert_eq!(cfg.active_port, v.id);
        remove(&mut cfg, &v.id).unwrap();
        assert!(cfg.active_port.is_empty() && cfg.larp_root.is_empty(), "no LarpCity left: nothing active");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    #[ignore = "reads GitHub"]
    fn catalog_reads_github() {
        for o in catalog() {
            println!("{}: {} {} {} bytes {}", o.kind.name, o.latest, o.published, o.size, o.error);
            assert!(o.error.is_empty(), "{}: {}", o.kind.name, o.error);
            assert!(!o.latest.is_empty());
        }
    }

    #[test]
    #[ignore = "downloads from GitHub"]
    fn download_is_checked() {
        let k = kind_info("darner").unwrap();
        let (_, asset) = release_file(k).unwrap();
        let dir = std::env::temp_dir().join(format!("ocaso-dl-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("darner.exe");
        crate::update::download_checked(&asset, k.repo, &dest, &|_, _, _| {}).unwrap();
        assert_eq!(fs::metadata(&dest).unwrap().len(), asset.size);
        let mut bad = asset.clone();
        bad.digest = Some(format!("sha256:{}", "0".repeat(64)));
        let e = crate::update::download_checked(&bad, k.repo, &dir.join("otro.exe"), &|_, _, _| {}).unwrap_err();
        assert!(e.contains("no coincide"), "{e}");
        assert!(!dir.join("otro.exe").exists() && !dir.join("otro.part").exists(), "a bad download leaves nothing behind");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn old_config_becomes_one_port() {
        let base = std::env::temp_dir().join(format!("ocaso-ports-old-{}", std::process::id()));
        fake_larp(&base);
        let mut cfg = LauncherConfig { larp_root: base.to_string_lossy().into_owned(), ..Default::default() };
        normalize(&mut cfg);
        assert_eq!(cfg.ports.len(), 1);
        assert_eq!(cfg.active_port, cfg.ports[0].id);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    #[ignore = "walks this PC's disks"]
    fn real_search_skips_network_drives() {
        let t = std::time::Instant::now();
        let roots = search_roots();
        let found = detect(&LauncherConfig::default());
        println!("roots {:?}, found {}, {:?}", roots.iter().filter(|r| r.as_os_str().len() == 3).collect::<Vec<_>>(), found.len(), t.elapsed());
        assert!(t.elapsed().as_secs() < 30);
    }
}
