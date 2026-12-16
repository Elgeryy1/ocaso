//! Online: the community multiplayer mods, in place of the old two-player co-op.
//!
//! Two of them, the player picks: VI:MP (github.com/VI-MP/VI-MP, GPL-3.0) and AmericasM
//! (github.com/Vonsek/AmericasM, AGPL-3.0). Each has its own launcher with its server list, and
//! each updates itself. Ocaso does what is around them:
//!   * downloads the latest stable release from the mod's own GitHub, checked against the SHA-256
//!     GitHub gives for that file (a different hash is thrown away);
//!   * points the mod's launcher at the port being played, writing the one setting its launcher
//!     reads for that (VI:MP: `larp` in %APPDATA%\ViMP\config.ini, cli/src/main.rs `config_path`;
//!     AmericasM: `target_runtime_dir` in %LOCALAPPDATA%\AmericasM\AmericasM.app\launcher-config.json,
//!     apps/americasm-installer/src/appdata.rs), so neither asks for the folder again;
//!   * puts the mods enabled for "online" into the port's mods folder (never a trainer) and opens
//!     the launcher with the port's cache folder (LARP_CACHE_DIR), so no shader is built twice.
//!     VI:MP keeps a launcher's LARP_* variables (cli/src/main.rs, `vimp play`).
//!
//! No code of theirs is copied here: only file names and setting names.

use crate::util::{err, Paths, Profile, Res};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub struct Def {
    pub id: &'static str,
    pub name: &'static str,
    pub author: &'static str,
    pub repo: &'static str,
    pub license: &'static str,
    /// The program that opens its launcher, in Ocaso's copy.
    exe: &'static str,
    /// Its default number of players per server (from its own server settings).
    pub players: u32,
}

pub const MODS: &[Def] = &[
    Def { id: "vimp", name: "VI:MP", author: "VI-MP", repo: "VI-MP/VI-MP", license: "GPL-3.0", exe: "vimp.exe", players: 32 },
    Def { id: "americasm", name: "AmericasM", author: "Vonsek", repo: "Vonsek/AmericasM", license: "AGPL-3.0", exe: "AmericasM.exe", players: 64 },
];

/// The largest file Ocaso downloads for one of them.
const MAX_DOWNLOAD: u64 = 128 * 1024 * 1024;

fn def(id: &str) -> Res<&'static Def> {
    MODS.iter().find(|d| d.id == id).ok_or_else(|| format!("no conozco el online «{id}»"))
}

/// Files each mod's launcher puts in the port's mods folder by itself. Ocaso leaves them where they
/// are: it neither takes them into its library nor removes them (mods.rs, adopt_foreign).
/// VI:MP: vimp.asi, vimp.ini and another mod's file it sets aside as *.vimp-saved (PLAYING.md).
/// AmericasM: americasm.asi, americasm_proxy.dll, americasm-signatures.toml and its marker
/// americasm-mp.enabled (HOST_INTEGRATION.md).
pub fn is_client_file(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n == "vimp.asi" || n == "vimp.ini" || n.ends_with(".vimp-saved") || n.starts_with("americasm") || n == "cta-mp.enabled"
}

fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(PathBuf::from).filter(|p| !p.as_os_str().is_empty())
}

/// Ocaso's copy of a mod: %LOCALAPPDATA%\es.ocaso.launcher\extras\online\<id>.
pub fn dir(base: &Path, id: &str) -> PathBuf {
    base.join("extras").join("online").join(id)
}

/// VI:MP's settings (cli/src/main.rs `config_path`): VIMP_CONFIG, else config.ini beside vimp.exe
/// when there is one (a portable copy), else %APPDATA%\ViMP\config.ini.
fn vimp_config(base: &Path) -> Option<PathBuf> {
    if let Some(p) = env_dir("VIMP_CONFIG") {
        return Some(p);
    }
    let beside = dir(base, "vimp").join("config.ini");
    if beside.is_file() {
        return Some(beside);
    }
    env_dir("APPDATA").map(|a| a.join("ViMP").join("config.ini"))
}

/// AmericasM's own folder (appdata.rs `AppDataLayout::resolve`): AMERICASM_APPDATA_DIR, else
/// %LOCALAPPDATA%\AmericasM.
fn americasm_home() -> Option<PathBuf> {
    env_dir("AMERICASM_APPDATA_DIR").or_else(|| env_dir("LOCALAPPDATA").map(|l| l.join("AmericasM")))
}

/// The program to open: AmericasM copies itself to its own folder the first time and updates that
/// copy, so that one when it is there; Ocaso's download otherwise.
fn program(base: &Path, d: &Def) -> Option<PathBuf> {
    if d.id == "americasm" {
        if let Some(p) = americasm_home().map(|h| h.join("AmericasM.app").join("AmericasM.exe")).filter(|p| p.is_file()) {
            return Some(p);
        }
    }
    Some(dir(base, d.id).join(d.exe)).filter(|p| p.is_file())
}

// ---------- the settings each launcher reads ----------

/// One `key=value` in a `[section]` of an INI text, keeping every other line (VI:MP's ini.rs rewrites
/// it the same way: order and comments kept).
pub fn ini_set(text: &str, section: &str, key: &str, value: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let sec = |l: &str| l.trim().strip_prefix('[').and_then(|s| s.strip_suffix(']')).map(|s| s.trim().to_string());
    let line = format!("{key}={value}");
    match lines.iter().position(|l| sec(l).is_some_and(|s| s.eq_ignore_ascii_case(section))) {
        Some(start) => {
            let end = lines[start + 1..].iter().position(|l| sec(l).is_some()).map_or(lines.len(), |n| start + 1 + n);
            let found = (start + 1..end).find(|&i| {
                let t = lines[i].trim();
                !t.starts_with(';') && !t.starts_with('#') && t.split_once('=').is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(key))
            });
            match found {
                Some(i) => lines[i] = line,
                None => {
                    let mut at = end;
                    while at > start + 1 && lines[at - 1].trim().is_empty() {
                        at -= 1;
                    }
                    lines.insert(at, line);
                }
            }
        }
        None => {
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push(format!("[{section}]"));
            lines.push(line);
        }
    }
    let mut out = lines.join("\r\n");
    out.push_str("\r\n");
    out
}

pub fn ini_get(text: &str, section: &str, key: &str) -> Option<String> {
    let mut inside = false;
    for l in text.lines() {
        let t = l.trim();
        if let Some(s) = t.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            inside = s.trim().eq_ignore_ascii_case(section);
            continue;
        }
        if inside && !t.starts_with(';') && !t.starts_with('#') {
            if let Some((k, v)) = t.split_once('=') {
                if k.trim().eq_ignore_ascii_case(key) && !v.trim().is_empty() {
                    return Some(v.trim().to_string());
                }
            }
        }
    }
    None
}

/// A player name both launchers take: letters, digits, space, `_`, `-` and `.`, 24 at most.
pub fn clean_name(n: &str) -> String {
    n.chars().filter(|c| c.is_alphanumeric() || " _-.".contains(*c)).take(24).collect::<String>().trim().to_string()
}

/// AmericasM's launcher-config.json is a flat object of strings (appdata.rs: every value is written
/// as a string). Its fields with `target_runtime_dir` set to `root`, the others kept.
pub fn americasm_config_with(text: &str, root: &str) -> String {
    let old: serde_json::Map<String, Value> = serde_json::from_str(text).unwrap_or_default();
    let get = |k: &str, d: &str| old.get(k).and_then(|v| v.as_str()).unwrap_or(d).to_string();
    let mut m = serde_json::Map::new();
    m.insert("target_runtime_dir".into(), Value::String(root.to_string()));
    m.insert("auto_update_on_launch".into(), Value::String(get("auto_update_on_launch", "true")));
    m.insert("series_s_mode".into(), Value::String(get("series_s_mode", "false")));
    m.insert("onboarding_dismissed".into(), Value::String(get("onboarding_dismissed", "false")));
    serde_json::to_string_pretty(&Value::Object(m)).unwrap_or_default() + "\n"
}

/// The port folder a mod's launcher is pointed at now ("" when none).
fn pointed_at(base: &Path, id: &str) -> String {
    match id {
        "vimp" => vimp_config(base).and_then(|p| fs::read_to_string(p).ok()).and_then(|t| ini_get(&t, "vimp", "larp")).unwrap_or_default(),
        _ => americasm_home()
            .and_then(|h| fs::read_to_string(h.join("AmericasM.app").join("launcher-config.json")).ok())
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v.get("target_runtime_dir").and_then(|s| s.as_str()).map(str::to_string))
            .unwrap_or_default(),
    }
}

/// Writes what the mod's launcher reads: the port's folder (and, for VI:MP, the player's name).
fn point_at(base: &Path, id: &str, root: &Path, name: &str) -> Res<()> {
    let root = root.to_string_lossy().into_owned();
    match id {
        "vimp" => {
            let path = vimp_config(base).ok_or("no encuentro la carpeta de ajustes de Windows (APPDATA)")?;
            let mut text = fs::read_to_string(&path).unwrap_or_default();
            text = ini_set(&text, "vimp", "larp", &root);
            // The build is found in the folder (RUNTIMES.md): a family chosen for another folder would be wrong here.
            if ini_get(&text, "vimp", "runtime").is_some_and(|r| r != "auto" && r != "larp") {
                text = ini_set(&text, "vimp", "runtime", "auto");
            }
            if !name.is_empty() {
                text = ini_set(&text, "vimp", "name", name);
            }
            if let Some(d) = path.parent() {
                fs::create_dir_all(d).map_err(err("crear la carpeta de ajustes de VI:MP"))?;
            }
            crate::util::write_atomic(&path, text.as_bytes())
        }
        _ => {
            let home = americasm_home().ok_or("no encuentro la carpeta de datos de Windows (LOCALAPPDATA)")?;
            let path = home.join("AmericasM.app").join("launcher-config.json");
            let text = fs::read_to_string(&path).unwrap_or_default();
            fs::create_dir_all(home.join("AmericasM.app")).map_err(err("crear la carpeta de AmericasM"))?;
            crate::util::write_atomic(&path, americasm_config_with(&text, &root).as_bytes())
        }
    }
}

// ---------- releases ----------

#[derive(Clone, Debug, PartialEq)]
pub struct Asset {
    pub tag: String,
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

/// Which file of a release Ocaso takes: VI:MP's zip (not its runtimes zip, not its Setup), AmericasM's
/// single program (its Setup.exe is the launcher itself, README "Play").
fn wanted(id: &str, name: &str) -> bool {
    match id {
        "vimp" => name.starts_with("VI-MP-v") && name.ends_with("-windows-x64.zip"),
        _ => name == "AmericasM-Setup.exe",
    }
}

/// The file to download from a /releases/latest answer, checked: from the mod's own repository,
/// with GitHub's SHA-256, not too big.
pub fn pick_asset(d: &Def, release: &Value) -> Res<Asset> {
    let tag = release.get("tag_name").and_then(|t| t.as_str()).unwrap_or("").to_string();
    if release.get("prerelease").and_then(|p| p.as_bool()).unwrap_or(false) || release.get("draft").and_then(|p| p.as_bool()).unwrap_or(false) {
        return Err(format!("la última versión de {} es de prueba: Ocaso solo instala versiones estables", d.name));
    }
    let assets = release.get("assets").and_then(|a| a.as_array()).cloned().unwrap_or_default();
    let a = assets
        .iter()
        .find(|a| a.get("name").and_then(|n| n.as_str()).is_some_and(|n| wanted(d.id, n)))
        .ok_or_else(|| format!("la versión {tag} de {} no trae el archivo para Windows", d.name))?;
    let s = |k: &str| a.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let url = s("browser_download_url");
    if !url.starts_with(&format!("https://github.com/{}/releases/download/", d.repo)) {
        return Err(format!("el archivo de {} no viene de su GitHub: no lo descargo", d.name));
    }
    let sha256 = s("digest").strip_prefix("sha256:").unwrap_or("").to_ascii_lowercase();
    if sha256.len() != 64 || !sha256.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("GitHub no da el SHA-256 de {}: no lo descargo sin poder comprobarlo", d.name));
    }
    let size = a.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
    if size == 0 || size > MAX_DOWNLOAD {
        return Err(format!("el archivo de {} tiene un tamaño que no espero: no lo descargo", d.name));
    }
    Ok(Asset { tag, name: s("name"), url, size, sha256 })
}

fn latest(d: &Def) -> Res<Asset> {
    let body = crate::gh::get(&format!("https://api.github.com/repos/{}/releases/latest", d.repo)).map_err(|r| r.msg)?;
    let v: Value = serde_json::from_str(&body).map_err(err("leer la versión de GitHub"))?;
    pick_asset(d, &v)
}

fn download(a: &Asset, dest: &Path, progress: &impl Fn(u64, u64)) -> Res<()> {
    let client = reqwest::blocking::Client::builder()
        .user_agent(concat!("Ocaso/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .timeout(std::time::Duration::from_secs(600))
        .build()
        .map_err(err("preparar la conexión"))?;
    let mut resp = client.get(&a.url).send().and_then(|r| r.error_for_status()).map_err(err("descargar"))?;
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
            return Err("el archivo es más grande de lo que dice GitHub: descarga descartada".into());
        }
        f.write_all(&buf[..n]).map_err(err("guardar la descarga"))?;
        h.update(&buf[..n]);
        progress(done, a.size);
    }
    let got: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != a.sha256 {
        return Err(format!("{}: el SHA-256 no coincide con el de GitHub, descarga descartada", a.name));
    }
    Ok(())
}

/// A zip entry's path inside the folder, without its first folder when every entry shares one
/// (VI:MP's zip holds VI-MP-vX.Y.Z-windows-x64\...). None when it would leave the folder.
fn entry_path(name: &str, top: Option<&str>) -> Option<PathBuf> {
    let rest = match top {
        Some(t) => name.strip_prefix(t)?.trim_start_matches('/'),
        None => name,
    };
    let p = Path::new(rest);
    if rest.is_empty() || rest.contains(':') || p.is_absolute() || p.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
        return None;
    }
    Some(p.to_path_buf())
}

fn unzip(archive: &Path, into: &Path) -> Res<()> {
    let mut z = zip::ZipArchive::new(File::open(archive).map_err(err("abrir la descarga"))?).map_err(err("leer el zip"))?;
    let names: Vec<String> = (0..z.len()).filter_map(|i| z.by_index(i).ok().map(|e| e.name().replace('\\', "/"))).collect();
    let first = names.first().and_then(|n| n.split('/').next()).map(|s| format!("{s}/"));
    let top = first.filter(|t| names.iter().all(|n| n.starts_with(t.as_str())));
    for i in 0..z.len() {
        let mut e = z.by_index(i).map_err(err("leer el zip"))?;
        let name = e.name().replace('\\', "/");
        if name.ends_with('/') {
            continue;
        }
        let rel = entry_path(&name, top.as_deref()).ok_or_else(|| format!("el zip trae una ruta que no acepto: {name}"))?;
        let to = into.join(rel);
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent).map_err(err("crear una carpeta"))?;
        }
        let mut out = File::create(&to).map_err(err("guardar un archivo"))?;
        std::io::copy(&mut e, &mut out).map_err(err("descomprimir"))?;
    }
    Ok(())
}

/// Downloads and puts in place the latest stable version of `id`. Returns a line for the player.
pub fn install(base: &Path, id: &str, progress: impl Fn(u64, u64)) -> Res<String> {
    let d = def(id)?;
    let a = latest(d)?;
    let dest = dir(base, d.id);
    let stage = base.join("extras").join("online").join(format!(".{}-{}", d.id, crate::util::stamp()));
    let _ = fs::remove_dir_all(&stage);
    fs::create_dir_all(&stage).map_err(err("crear una carpeta temporal"))?;
    let r = (|| {
        let file = stage.join(&a.name);
        download(&a, &file, &progress)?;
        let files = stage.join("archivos");
        fs::create_dir_all(&files).map_err(err("crear una carpeta temporal"))?;
        if a.name.ends_with(".zip") {
            unzip(&file, &files)?;
        } else {
            fs::rename(&file, files.join(d.exe)).map_err(err("preparar el programa"))?;
        }
        if !files.join(d.exe).is_file() {
            return Err(format!("la descarga de {} no trae {}", d.name, d.exe));
        }
        // Over what was there: the launcher's own files (its settings, a server folder) stay.
        fs::create_dir_all(&dest).map_err(err("crear la carpeta del online"))?;
        crate::util::copy_dir(&files, &dest)?;
        fs::write(dest.join("ocaso-version.txt"), &a.tag).map_err(err("apuntar la versión"))?;
        Ok(())
    })();
    let _ = fs::remove_dir_all(&stage);
    r?;
    Ok(format!("{} {} instalado", d.name, a.tag))
}

// ---------- what the page shows ----------

#[derive(Serialize)]
pub struct ModState {
    pub id: String,
    pub name: String,
    pub author: String,
    pub page: String,
    pub license: String,
    pub players: u32,
    pub installed: bool,
    /// What Ocaso installed ("" when it came from elsewhere); the launcher updates itself after that.
    pub version: String,
    pub latest: String,
    pub latest_error: String,
    /// The port folder its launcher plays now ("" when none).
    pub pointed_at: String,
}

#[derive(Serialize)]
pub struct OnlineState {
    pub mods: Vec<ModState>,
    pub name: String,
    /// A trainer the store put beside the port's exe: it would load online too.
    pub trainer_beside: String,
    /// Mods of the library enabled for online.
    pub online_mods: Vec<String>,
}

pub fn state(base: &Path, paths: Option<&Paths>, name: &str) -> OnlineState {
    let mods = MODS
        .iter()
        .map(|d| {
            let (latest, latest_error) = match latest(d) {
                Ok(a) => (a.tag, String::new()),
                Err(e) => (String::new(), e),
            };
            ModState {
                id: d.id.into(),
                name: d.name.into(),
                author: d.author.into(),
                page: format!("https://github.com/{}", d.repo),
                license: d.license.into(),
                players: d.players,
                installed: program(base, d).is_some(),
                version: fs::read_to_string(dir(base, d.id).join("ocaso-version.txt")).unwrap_or_default().trim().to_string(),
                latest,
                latest_error,
                pointed_at: pointed_at(base, d.id),
            }
        })
        .collect();
    OnlineState {
        mods,
        name: name.to_string(),
        trainer_beside: paths.and_then(crate::tienda::trainer_beside_exe).unwrap_or_default(),
        online_mods: paths.map(|p| crate::mods::enabled_names(p, Profile::Coop)).unwrap_or_default(),
    }
}

/// Gets the port ready and opens the mod's launcher. Returns a line for the player.
pub fn open(base: &Path, paths: &Paths, id: &str, name: &str) -> Res<String> {
    let d = def(id)?;
    let exe = program(base, d).ok_or_else(|| format!("{} no está instalado: pulsa «instalar»", d.name))?;
    crate::util::ensure_no_port_running("abrir el online")?;
    // what an earlier safe-mode game set aside goes back first
    crate::crash::restore(paths)?;
    if let Some(t) = crate::tienda::trainer_beside_exe(paths) {
        return Err(format!("{t} es un menú de trucos y se cargaría en el online: quítalo en «tienda» para jugar con otros"));
    }
    let loaded = crate::mods::sync(paths, Profile::Coop)?;
    point_at(base, d.id, &paths.root, &clean_name(name))?;
    let mut c = std::process::Command::new(&exe);
    c.current_dir(exe.parent().unwrap_or(Path::new("."))).env("LARP_CACHE_DIR", paths.cache());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        c.creation_flags(CREATE_NEW_PROCESS_GROUP);
    }
    c.spawn().map_err(|e| format!("no se pudo abrir {} ({e})", d.name))?;
    Ok(if loaded.is_empty() {
        format!("{} abierto: elige un servidor y pulsa conectar", d.name)
    } else {
        format!("{} abierto con tus mods del online ({}): elige un servidor y pulsa conectar", d.name, loaded.join(", "))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ini_keeps_other_lines() {
        let t = "; mine\r\n[vimp]\r\nname=Ana\r\nlarp=C:\\old\r\n\r\n[other]\r\nx=1\r\n";
        let n = ini_set(t, "vimp", "larp", "D:\\VODKA");
        assert!(n.contains("; mine") && n.contains("name=Ana") && n.contains("[other]") && n.contains("x=1"));
        assert_eq!(ini_get(&n, "vimp", "larp").as_deref(), Some("D:\\VODKA"));
        assert!(!n.contains("C:\\old"));
        let added = ini_set(t, "vimp", "runtime", "auto");
        let i = added.find("runtime=auto").unwrap();
        assert!(i < added.find("[other]").unwrap(), "inside [vimp], not after the next section");
        let fresh = ini_set("", "vimp", "larp", "X");
        assert_eq!(ini_get(&fresh, "vimp", "larp").as_deref(), Some("X"));
        assert_eq!(ini_get(&fresh, "other", "larp"), None);
    }

    #[test]
    fn americasm_config_keeps_its_choices() {
        let old = r#"{ "target_runtime_dir": "C:\\old", "auto_update_on_launch": "false", "series_s_mode": "true", "onboarding_dismissed": "true" }"#;
        let v: Value = serde_json::from_str(&americasm_config_with(old, "D:\\VODKA\\VODKA")).unwrap();
        assert_eq!(v["target_runtime_dir"], "D:\\VODKA\\VODKA");
        assert_eq!(v["auto_update_on_launch"], "false");
        assert_eq!(v["series_s_mode"], "true");
        let v: Value = serde_json::from_str(&americasm_config_with("", "X")).unwrap();
        assert_eq!(v["auto_update_on_launch"], "true", "its own defaults when there was nothing");
        assert!(v.as_object().unwrap().values().all(|x| x.is_string()), "a flat object of strings, as AmericasM reads it");
    }

    #[test]
    fn names_and_client_files() {
        assert_eq!(clean_name("  Ana=[x]\r\n "), "Anax");
        assert_eq!(clean_name(&"a".repeat(40)).len(), 24);
        for f in ["vimp.asi", "VIMP.INI", "ViceHook.dll.vimp-saved", "americasm.asi", "americasm_proxy.dll", "americasm-signatures.toml", "americasm-mp.enabled"] {
            assert!(is_client_file(f), "{f}");
        }
        for f in ["ViceHook.dll", "Kerosene.asi", "vise.dll"] {
            assert!(!is_client_file(f), "{f}");
        }
    }

    fn release(name: &str, url: &str, digest: &str) -> Value {
        json!({ "tag_name": "v1.2.3", "prerelease": false, "draft": false,
            "assets": [{ "name": "VI-MP-runtimes-v1.2.3-x64.zip", "browser_download_url": "https://github.com/VI-MP/VI-MP/releases/download/v1.2.3/r.zip", "size": 9, "digest": format!("sha256:{}", "a".repeat(64)) },
                       { "name": name, "browser_download_url": url, "size": 1000, "digest": digest }] })
    }

    #[test]
    fn picks_only_a_checked_file_from_its_own_github() {
        let ok = format!("sha256:{}", "B".repeat(64));
        let a = pick_asset(&MODS[0], &release("VI-MP-v1.2.3-windows-x64.zip", "https://github.com/VI-MP/VI-MP/releases/download/v1.2.3/VI-MP-v1.2.3-windows-x64.zip", &ok)).unwrap();
        assert_eq!(a.name, "VI-MP-v1.2.3-windows-x64.zip", "the client zip, not the runtimes one");
        assert_eq!(a.sha256, "b".repeat(64));
        assert!(pick_asset(&MODS[0], &release("VI-MP-v1.2.3-windows-x64.zip", "https://evil.example/VI-MP-v1.2.3-windows-x64.zip", &ok)).is_err());
        assert!(pick_asset(&MODS[0], &release("VI-MP-v1.2.3-windows-x64.zip", "https://github.com/VI-MP/VI-MP/releases/download/v1.2.3/x.zip", "")).is_err(), "no hash, no download");
        let mut pre = release("VI-MP-v1.2.3-windows-x64.zip", "https://github.com/VI-MP/VI-MP/releases/download/v1.2.3/x.zip", &ok);
        pre["prerelease"] = json!(true);
        assert!(pick_asset(&MODS[0], &pre).is_err());
        let am = pick_asset(&MODS[1], &json!({ "tag_name": "v3.3.0", "assets": [
            { "name": "americasm.asi", "browser_download_url": "https://github.com/Vonsek/AmericasM/releases/download/v3.3.0/americasm.asi", "size": 5, "digest": ok },
            { "name": "AmericasM-Setup.exe", "browser_download_url": "https://github.com/Vonsek/AmericasM/releases/download/v3.3.0/AmericasM-Setup.exe", "size": 5000, "digest": ok }] })).unwrap();
        assert_eq!(am.name, "AmericasM-Setup.exe");
    }

    /// Downloads both mods' latest releases into a temporary folder (nothing is run).
    /// cargo test --lib online::tests::real_install -- --ignored
    #[test]
    #[ignore]
    fn real_install() {
        let base = std::env::temp_dir().join(format!("ocaso-online-test-{}", std::process::id()));
        for d in MODS {
            let line = install(&base, d.id, |_, _| {}).unwrap();
            assert!(dir(&base, d.id).join(d.exe).is_file(), "{line}");
            assert!(!fs::read_to_string(dir(&base, d.id).join("ocaso-version.txt")).unwrap().is_empty());
            println!("{line}");
        }
        assert!(dir(&base, "vimp").join("vimp.asi").is_file(), "VI:MP's client sits beside vimp.exe");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn zip_paths_stay_inside() {
        let top = Some("VI-MP-v1-windows-x64/");
        assert_eq!(entry_path("VI-MP-v1-windows-x64/vimp.exe", top), Some(PathBuf::from("vimp.exe")));
        assert_eq!(entry_path("VI-MP-v1-windows-x64/cs/a.dll", top), Some(PathBuf::from("cs/a.dll")));
        assert_eq!(entry_path("VI-MP-v1-windows-x64/../x.exe", top), None);
        assert_eq!(entry_path("C:/x.exe", None), None);
        assert_eq!(entry_path("vimp.exe", None), Some(PathBuf::from("vimp.exe")));
    }
}
