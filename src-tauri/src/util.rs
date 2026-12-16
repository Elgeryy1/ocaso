//! Shared paths, launcher config and small file helpers.
//!
//! Hard rules this module enforces for everyone else:
//! - the shader / pipeline cache (`<root>\cache`) is never written, moved or deleted here;
//! - every file we are about to change is copied to `<root>\enhanced\backups` first.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const TITLE_ID: &str = "7952987A";
pub const TITLE_EXE: &str = "game_scarlett_master.exe";

pub type Res<T> = Result<T, String>;

pub fn err<E: std::fmt::Display>(ctx: &str) -> impl FnOnce(E) -> String + '_ {
    move |e| format!("{ctx}: {e}")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Profile {
    Main,
    Sandbox,
    Coop,
}

impl Profile {
    pub fn parse(s: &str) -> Res<Profile> {
        match s {
            "main" => Ok(Profile::Main),
            "sandbox" => Ok(Profile::Sandbox),
            "coop" => Ok(Profile::Coop),
            _ => Err(format!("perfil desconocido: {s}")),
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Profile::Main => "main",
            Profile::Sandbox => "sandbox",
            Profile::Coop => "coop",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct LauncherConfig {
    pub larp_root: String,
    /// "x" or "s": the console LarpCity presents to the title.
    pub console: String,
    pub hdr: bool,
    pub intro: bool,
    pub backup_before_launch: bool,
    pub keep_auto_backups: u32,
    pub shortcut_offered: bool,
    /// LarpCity's input mode (LARP_CONTROLS): "auto" (pad and mouse & keyboard together), "mnk" or "pad".
    pub input: String,
    /// Button icons the game shows (LARP_PROMPTS): "auto", "xbox", "playstation" or "keys".
    pub prompts: String,
    /// The player's name in the online mods (see online.rs); "" leaves each launcher's own.
    pub online_name: String,
    /// The installs that run the game (see ports.rs). `larp_root` is always the active one's folder.
    pub ports: Vec<crate::ports::Port>,
    pub active_port: String,
    /// "facil" (few, plain choices) or "experto" (every page and option).
    pub mode: String,
    /// The first-run assistant has been completed (or skipped).
    pub onboarded: bool,
    /// On battery, play with the "rendimiento" preset and Series S (see power.rs).
    pub laptop_mode: bool,
    /// Per profile, the player's own values while the preset is in for the battery.
    pub laptop_saved: std::collections::HashMap<String, std::collections::HashMap<String, String>>,
    /// Discord: show what you play, and let friends join your co-op game from there.
    pub discord: crate::discord::DiscordConfig,
    /// Ocaso's own updates: "estable" (releases) or "beta" (pre-releases too, see selfup.rs).
    pub channel: String,
}

impl Default for LauncherConfig {
    fn default() -> Self {
        LauncherConfig {
            larp_root: String::new(),
            console: "s".into(),
            hdr: false,
            intro: false,
            backup_before_launch: true,
            keep_auto_backups: 10,
            shortcut_offered: false,
            input: "auto".into(),
            prompts: "auto".into(),
            online_name: String::new(),
            ports: vec![],
            active_port: String::new(),
            mode: "facil".into(),
            onboarded: false,
            laptop_mode: true,
            laptop_saved: Default::default(),
            discord: Default::default(),
            channel: "estable".into(),
        }
    }
}

pub fn config_path(app_dir: &Path) -> PathBuf {
    app_dir.join("launcher.json")
}

/// A launcher.json that cannot be read (cut short by a power cut, or from another Ocaso version) is
/// moved aside as launcher.json.danado-<stamp> before the defaults are used, so saving them never
/// destroys the player's ports and settings: they can still be recovered from it.
pub fn load_config(app_dir: &Path) -> LauncherConfig {
    let path = config_path(app_dir);
    let parsed = match fs::read(&path) {
        Ok(raw) => match String::from_utf8(raw).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str::<LauncherConfig>(&s).map_err(|e| e.to_string())) {
            Ok(c) => Some(c),
            Err(why) => {
                let aside = app_dir.join(format!("launcher.json.danado-{}", stamp()));
                if fs::rename(&path, &aside).is_err() {
                    let _ = fs::copy(&path, &aside);
                }
                eprintln!("launcher.json no se puede leer ({why}): apartado en {}", aside.display());
                None
            }
        },
        Err(_) => None,
    };
    let mut cfg: LauncherConfig = parsed.unwrap_or_default();
    if cfg.larp_root.is_empty() {
        if let Some(found) = guess_root() {
            cfg.larp_root = found.to_string_lossy().into_owned();
        }
    }
    if cfg.console != "x" && cfg.console != "s" {
        cfg.console = "s".into();
    }
    if cfg.channel != "estable" && cfg.channel != "beta" {
        cfg.channel = "estable".into();
    }
    if cfg.mode != "facil" && cfg.mode != "experto" {
        cfg.mode = "facil".into();
    }
    crate::ports::normalize(&mut cfg);
    cfg
}

pub fn save_config(app_dir: &Path, cfg: &LauncherConfig) -> Res<()> {
    fs::create_dir_all(app_dir).map_err(err("crear la carpeta de configuración"))?;
    let s = serde_json::to_string_pretty(cfg).map_err(err("serializar la configuración"))?;
    write_atomic(&config_path(app_dir), s.as_bytes()).map_err(|e| format!("guardar la configuración: {e}"))
}

/// A Larp folder has bin\larp.exe and at least one of data\, cache\ or game-dir.txt.
pub fn is_larp_root(p: &Path) -> bool {
    p.join("bin").join("larp.exe").is_file()
        && (p.join("data").is_dir() || p.join("cache").is_dir() || p.join("game-dir.txt").is_file())
}

fn guess_root() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from)?;
    let downloads = home.join("Downloads");
    let mut candidates = vec![];
    if let Ok(rd) = fs::read_dir(&downloads) {
        for e in rd.flatten() {
            let p = e.path();
            if is_larp_root(&p) {
                candidates.push(p.clone());
            }
            let inner = p.join("Larp");
            if is_larp_root(&inner) {
                candidates.push(inner);
            }
        }
    }
    candidates.sort_by_key(|p| fs::metadata(p.join("data")).and_then(|m| m.modified()).ok());
    candidates.pop()
}

/// A VODKA folder, as its zip unpacks: vodka.exe beside its shader-replace folder.
pub fn is_vodka_root(p: &Path) -> bool {
    p.join("vodka.exe").is_file() && p.join("shader-replace").is_dir()
}

/// A folder "jugar" can start: LarpCity or VODKA, which shares its layout.
pub fn is_game_root(p: &Path) -> bool {
    is_larp_root(p) || is_vodka_root(p)
}

pub struct Paths {
    pub root: PathBuf,
    /// VODKA (vodka.exe at the top) rather than LarpCity (bin\larp.exe).
    pub vodka: bool,
}

impl Paths {
    pub fn new(root: &str) -> Res<Paths> {
        let root = PathBuf::from(root);
        if is_larp_root(&root) {
            return Ok(Paths { root, vodka: false });
        }
        if is_vodka_root(&root) {
            return Ok(Paths { root, vodka: true });
        }
        Err(format!(
            "{} no es una carpeta de LarpCity ni de VODKA (falta bin\\larp.exe con data\\, cache\\ o game-dir.txt, o vodka.exe con shader-replace\\)",
            root.display()
        ))
    }
    /// What "jugar" starts: bin\larp.exe, or VODKA's vodka.exe.
    pub fn larp_exe(&self) -> PathBuf {
        if self.vodka { self.root.join("vodka.exe") } else { self.root.join("bin").join("larp.exe") }
    }
    pub fn cache(&self) -> PathBuf {
        self.root.join("cache")
    }
    pub fn logs(&self) -> PathBuf {
        self.root.join("logs")
    }
    pub fn data_dir(&self, p: Profile) -> PathBuf {
        match p {
            Profile::Main => self.root.join("data"),
            Profile::Sandbox => self.root.join("data-sandbox"),
            Profile::Coop => self.root.join("data-coop"),
        }
    }
    pub fn title_dir(&self, p: Profile) -> PathBuf {
        self.data_dir(p).join(TITLE_ID)
    }
    pub fn settings_ini(&self, p: Profile) -> PathBuf {
        self.title_dir(p).join("settings.ini")
    }
    pub fn saves_dir(&self, p: Profile) -> PathBuf {
        self.title_dir(p).join("saves")
    }
    pub fn options_ini(&self) -> PathBuf {
        self.root.join("options.ini")
    }
    pub fn controls_ini(&self) -> PathBuf {
        self.root.join("controls.ini")
    }
    pub fn enhanced(&self) -> PathBuf {
        self.root.join("enhanced")
    }
    pub fn backups(&self) -> PathBuf {
        self.enhanced().join("backups")
    }
    pub fn game_dir(&self) -> Res<PathBuf> {
        let raw = fs::read(self.root.join("game-dir.txt"))
            .map_err(|_| "Ocaso aún no sabe dónde está el juego: en «ports», pulsa «configurar»".to_string())?;
        let text = decode_text(&raw);
        let line = text.lines().next().unwrap_or("").trim().trim_matches('"').to_string();
        if line.is_empty() {
            return Err("game-dir.txt está vacío".into());
        }
        Ok(PathBuf::from(line))
    }
}

/// UTF-8 (with or without BOM) or UTF-16 LE text, as PowerShell may write either.
pub fn decode_text(raw: &[u8]) -> String {
    if raw.starts_with(&[0xFF, 0xFE]) {
        let u16s: Vec<u16> = raw[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&u16s);
    }
    let body = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(raw);
    String::from_utf8_lossy(body).into_owned()
}

pub fn stamp() -> String {
    chrono::Local::now().format("%Y%m%d-%H%M%S").to_string()
}

/// Copies a config file into enhanced\backups\config before it is changed, keeping the newest 30.
pub fn backup_file(paths: &Paths, file: &Path, tag: &str) -> Res<Option<PathBuf>> {
    if !file.is_file() {
        return Ok(None);
    }
    let dir = paths.backups().join("config");
    fs::create_dir_all(&dir).map_err(err("crear la carpeta de copias"))?;
    let name = file.file_name().unwrap().to_string_lossy();
    let dest = dir.join(format!("{tag}-{name}-{}.bak", stamp()));
    fs::copy(file, &dest).map_err(err("copiar el archivo antes de cambiarlo"))?;
    rotate(&dir, &format!("{tag}-{name}-"), 30);
    Ok(Some(dest))
}

/// Keeps only the newest `keep` files in `dir` whose name starts with `prefix`.
pub fn rotate(dir: &Path, prefix: &str, keep: usize) {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.file_name().map(|n| n.to_string_lossy().starts_with(prefix)).unwrap_or(false))
        .collect();
    files.sort();
    while files.len() > keep {
        let f = files.remove(0);
        let _ = fs::remove_file(f);
    }
}

/// Writes through a temporary file in the same folder, then renames over the target.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Res<()> {
    let tmp = path.with_extension("enhanced-tmp");
    fs::write(&tmp, bytes).map_err(err("escribir el archivo temporal"))?;
    fs::rename(&tmp, path).map_err(err("reemplazar el archivo"))
}

pub fn copy_dir(src: &Path, dst: &Path) -> Res<u64> {
    let mut n = 0;
    fs::create_dir_all(dst).map_err(err("crear la carpeta de destino"))?;
    for e in fs::read_dir(src).map_err(err("leer la carpeta"))? {
        let e = e.map_err(err("leer la carpeta"))?;
        let from = e.path();
        let to = dst.join(e.file_name());
        if from.is_dir() {
            n += copy_dir(&from, &to)?;
        } else {
            fs::copy(&from, &to).map_err(err("copiar un archivo"))?;
            n += 1;
        }
    }
    Ok(n)
}

/// A LarpCity whose shader cache has been started: cache\pipelines has something in it.
pub fn cache_built(root: &Path) -> bool {
    fs::read_dir(root.join("cache").join("pipelines")).map(|mut r| r.next().is_some()).unwrap_or(false)
}

/// The drive letter of `p` ("D") when that drive is not there now: a disk unplugged or asleep.
pub fn missing_drive(p: &Path) -> Option<String> {
    use std::path::Component;
    let Some(Component::Prefix(pre)) = p.components().next() else { return None };
    let s = pre.as_os_str().to_string_lossy().to_uppercase();
    (s.len() == 2 && s.ends_with(':') && !Path::new(&format!("{s}\\")).exists()).then(|| s[..1].to_string())
}

pub fn count_files(p: &Path) -> u64 {
    let mut total = 0;
    if let Ok(rd) = fs::read_dir(p) {
        for e in rd.flatten() {
            match e.file_type() {
                Ok(t) if t.is_dir() => total += count_files(&e.path()),
                Ok(_) => total += 1,
                Err(_) => {}
            }
        }
    }
    total
}

#[cfg(windows)]
pub fn hidden_command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let mut c = std::process::Command::new(program);
    c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    c
}

#[cfg(not(windows))]
pub fn hidden_command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    std::process::Command::new(program)
}

/// Is any larp.exe running? Returns its pid.
pub fn larp_running() -> Option<u32> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    sys.processes()
        .values()
        .find(|p| { let n = p.name().to_string_lossy(); n.eq_ignore_ascii_case("larp.exe") || n.eq_ignore_ascii_case("vodka.exe") })
        .map(|p| p.pid().as_u32())
}

/// Any of these programs running (case-insensitive process names).
pub fn running_named(names: &[&str]) -> Option<String> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    sys.processes().values().find_map(|p| {
        let n = p.name().to_string_lossy().to_lowercase();
        names.contains(&n.as_str()).then_some(n)
    })
}

/// The game running under any port Ocaso knows (LarpCity, Darner, ReVIctory, VODKA): its process name.
pub fn any_port_running() -> Option<String> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    sys.processes().values().find_map(|p| {
        let n = p.name().to_string_lossy().to_lowercase();
        ["larp.exe", "darner.exe", "victory.exe", "vodka.exe"].contains(&n.as_str()).then_some(n)
    })
}

/// Tests that install into a test folder set this: the player's own game may be open meanwhile.
#[cfg(test)]
pub static TEST_IGNORE_RUNNING_GAME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn ensure_no_port_running(what: &str) -> Res<()> {
    #[cfg(test)]
    if TEST_IGNORE_RUNNING_GAME.load(std::sync::atomic::Ordering::SeqCst) {
        return Ok(());
    }
    if let Some(n) = any_port_running() {
        return Err(format!("el juego está abierto ({n}): ciérralo antes de {what}"));
    }
    Ok(())
}

pub fn ensure_not_running(what: &str) -> Res<()> {
    #[cfg(test)]
    if TEST_IGNORE_RUNNING_GAME.load(std::sync::atomic::Ordering::SeqCst) {
        return Ok(());
    }
    if larp_running().is_some() {
        return Err(format!("el juego está abierto: ciérralo antes de {what}"));
    }
    Ok(())
}

#[cfg(test)]
mod drive_tests {
    use super::*;

    /// A launcher.json cut short is set aside (not overwritten), and saving goes through a temporary file.
    #[test]
    fn a_broken_launcher_json_is_kept_aside() {
        let dir = std::env::temp_dir().join(format!("ocaso-config-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let cut: &[u8] = br#"{"larp_root": "C:\\Lar"#;
        fs::write(config_path(&dir), cut).unwrap();
        let mut cfg = load_config(&dir);
        assert_eq!(cfg.mode, "facil");
        let aside: Vec<_> = fs::read_dir(&dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("launcher.json.danado-")).collect();
        assert_eq!(aside.len(), 1);
        assert_eq!(fs::read(aside[0].path()).unwrap(), cut);
        assert!(!config_path(&dir).exists());
        cfg.mode = "experto".into();
        save_config(&dir, &cfg).unwrap();
        assert_eq!(load_config(&dir).mode, "experto");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2, "no temporary file left");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_drive_is_named_and_a_present_one_is_not() {
        let gone = ('F'..='W').find(|c| !Path::new(&format!("{c}:\\")).exists()).expect("a free drive letter");
        assert_eq!(missing_drive(Path::new(&format!(r"{gone}:\GTA6\Larp"))), Some(gone.to_string()));
        assert_eq!(missing_drive(&std::env::temp_dir()), None);
        assert_eq!(missing_drive(Path::new(r"\\nas\juegos\Larp")), None);
    }
}
