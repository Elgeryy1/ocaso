//! LarpCity updater: official releases only (github.com/larpcity/larp), stable channel only.
//!
//! The update never writes into the current Larp folder. It extracts the new FULL zip into a
//! new folder beside it and runs that package's own update-from-old-folder.ps1 with -Mode
//! Copy, so the old folder (and its shader cache) stays exactly as it is and remains a way
//! back. The launcher's own data (enhanced\) and the sandbox profile (data-sandbox\) are
//! copied over too, since LarpCity's script does not know about them.

use crate::util::{copy_dir, err, ensure_not_running, hidden_command, is_larp_root, Paths, Res};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const LARP_REPO: &str = "larpcity/larp";
pub const UA: &str = "ocaso-launcher";

#[derive(Deserialize, Serialize, Clone)]
pub struct Asset {
    pub name: String,
    pub browser_download_url: String,
    pub size: u64,
    /// "sha256:<hex>", as GitHub computes it for every release file.
    #[serde(default)]
    pub digest: Option<String>,
}

#[derive(Deserialize)]
pub struct Release {
    pub tag_name: String,
    pub name: Option<String>,
    pub body: Option<String>,
    pub published_at: Option<String>,
    pub html_url: String,
    pub prerelease: bool,
    pub assets: Vec<Asset>,
}

/// The latest stable release of `owner/repo` on GitHub.
pub fn github_latest(repo: &str) -> Res<Release> {
    let rel: Release = client()?
        .get(format!("https://api.github.com/repos/{repo}/releases/latest"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(err("conectar con GitHub"))?
        .error_for_status()
        .map_err(|e| if e.status().map(|s| s.as_u16()) == Some(404) { "no tiene versiones publicadas".to_string() } else { format!("GitHub respondió con un error: {e}") })?
        .json()
        .map_err(err("leer la respuesta de GitHub"))?;
    if rel.prerelease {
        return Err("su última versión es de prueba: no se ofrece".into());
    }
    Ok(rel)
}

/// Downloads one release file to `dest` and checks it against the SHA-256 GitHub publishes for it.
/// Writes to `dest.part` first, so a failed download never replaces anything.
pub fn download_checked(asset: &Asset, repo: &str, dest: &Path, progress: &impl Fn(u64, u64, &str)) -> Res<()> {
    if !asset.browser_download_url.starts_with(&format!("https://github.com/{repo}/releases/download/")) {
        return Err("la descarga no apunta a las releases oficiales de ese port".into());
    }
    let want = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .map(|d| d.to_lowercase())
        .ok_or("GitHub no da el SHA-256 de este archivo: no lo instalo sin poder comprobarlo")?;
    let part = dest.with_extension("part");
    progress(0, asset.size, "descargando");
    let mut resp = reqwest::blocking::Client::builder()
        .user_agent(UA)
        .build()
        .map_err(err("preparar la descarga"))?
        .get(&asset.browser_download_url)
        .send()
        .map_err(err("descargar"))?
        .error_for_status()
        .map_err(err("descargar"))?;
    let mut f = File::create(&part).map_err(err("crear el archivo"))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut done = 0u64;
    loop {
        let n = resp.read(&mut buf).map_err(err("descargar"))?;
        if n == 0 {
            break;
        }
        f.write_all(&buf[..n]).map_err(err("guardar la descarga"))?;
        hasher.update(&buf[..n]);
        done += n as u64;
        progress(done, asset.size, "descargando");
    }
    drop(f);
    progress(done, asset.size, "comprobando SHA-256");
    let got: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != want {
        let _ = fs::remove_file(&part);
        return Err("el SHA-256 no coincide con el que publica GitHub: descarga descartada".into());
    }
    fs::rename(&part, dest).map_err(err("guardar la descarga"))?;
    Ok(())
}

#[derive(Serialize, Clone)]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub newer: bool,
    pub title: String,
    pub notes: String,
    pub published: String,
    pub url: String,
    pub asset: Option<Asset>,
    pub sums: Option<Asset>,
}

fn parse_ver(v: &str) -> Vec<u64> {
    v.trim_start_matches('v')
        .split(|c: char| c == '-' || c == '+')
        .next()
        .unwrap_or("")
        .split('.')
        .map(|p| p.parse().unwrap_or(0))
        .collect()
}

fn client() -> Res<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .user_agent(UA)
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(err("preparar la conexión"))
}

/// The NVIDIA Windows FULL zip: names change between versions, so match on parts.
fn pick_asset(assets: &[Asset]) -> Option<Asset> {
    assets
        .iter()
        .find(|a| {
            let n = a.name.to_lowercase();
            n.ends_with(".zip") && n.contains("windows") && n.contains("full")
                && !n.contains("amd") && !n.contains("arc") && !n.contains("linux")
        })
        .cloned()
}

pub fn check(paths: &Paths) -> Res<UpdateInfo> {
    if paths.vodka {
        return Err("con VODKA elegido, esto es para LarpCity: VODKA se actualiza en «ports», en su tarjeta".into());
    }
    let (line, _) = crate::system::build_info(paths);
    let current = crate::system::version_of(&line);
    latest_release(&current)
}

/// The latest stable LarpCity release, compared with `current` ("" when nothing is installed).
pub fn latest_release(current: &str) -> Res<UpdateInfo> {
    let current = current.to_string();
    let rel = github_latest(LARP_REPO)?;
    let newer = parse_ver(&rel.tag_name) > parse_ver(&current);
    let sums = rel.assets.iter().find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt")).cloned();
    Ok(UpdateInfo {
        current,
        latest: rel.tag_name.clone(),
        newer,
        title: rel.name.unwrap_or(rel.tag_name),
        notes: rel.body.unwrap_or_default(),
        published: rel.published_at.unwrap_or_default().chars().take(10).collect(),
        url: rel.html_url,
        asset: pick_asset(&rel.assets),
        sums,
    })
}

/// Downloads, verifies (SHA256SUMS.txt when the release has one), extracts beside the
/// current folder and runs the package's own migration. Returns the new Larp folder.
pub fn install(paths: &Paths, info: &UpdateInfo, progress: impl Fn(u64, u64, &str)) -> Res<PathBuf> {
    ensure_not_running("actualizar LarpCity")?;
    let asset = info.asset.clone().ok_or("esta versión no trae el zip FULL de Windows para NVIDIA")?;
    check_official(&asset)?;
    let parent = paths.root.parent().and_then(|p| p.parent()).ok_or("no encuentro la carpeta superior")?.to_path_buf();
    let stem = asset.name.trim_end_matches(".zip").to_string();
    let target = parent.join(&stem);
    if target.exists() {
        return Err(format!("ya existe {}: bórrala o renómbrala si quieres repetir la actualización", target.display()));
    }
    let zip_path = parent.join(&asset.name);
    let done = download_verified(info, &asset, &zip_path, &progress)?;
    // extract
    progress(done, asset.size, "descomprimiendo");
    extract(&zip_path, &target)?;
    let new_root = find_larp(&target).ok_or("el zip no contiene una carpeta Larp válida")?;
    migrate_from_old(paths, &new_root, done, asset.size, &progress)?;
    progress(done, asset.size, "listo");
    Ok(new_root)
}

/// A fresh LarpCity in `parent\<name of the zip>` (a new port, nothing to bring over).
/// Returns the Larp folder inside it.
pub fn install_fresh(parent: &Path, progress: impl Fn(u64, u64, &str)) -> Res<PathBuf> {
    let info = latest_release("")?;
    let asset = info.asset.clone().ok_or("la última versión no trae el zip FULL de Windows para NVIDIA")?;
    check_official(&asset)?;
    fs::create_dir_all(parent).map_err(err("crear la carpeta de destino"))?;
    let stem = asset.name.trim_end_matches(".zip").to_string();
    let target = parent.join(&stem);
    if target.exists() {
        return Err(format!("ya existe {}: elige otra carpeta o añádela como port", target.display()));
    }
    let zip_path = parent.join(&asset.name);
    let done = download_verified(&info, &asset, &zip_path, &progress)?;
    progress(done, asset.size, "descomprimiendo");
    extract(&zip_path, &target)?;
    let _ = fs::remove_file(&zip_path);
    let root = find_larp(&target).ok_or("el zip no contiene una carpeta Larp válida")?;
    progress(done, asset.size, "listo");
    Ok(root)
}

fn check_official(asset: &Asset) -> Res<()> {
    if !asset.browser_download_url.starts_with("https://github.com/larpcity/larp/releases/download/") {
        return Err("la descarga no apunta a las releases oficiales de LarpCity".into());
    }
    Ok(())
}

/// Downloads `asset` to `zip_path` and checks it against the release's SHA256SUMS.txt when it has
/// one. Returns the bytes downloaded.
fn download_verified(info: &UpdateInfo, asset: &Asset, zip_path: &Path, progress: &impl Fn(u64, u64, &str)) -> Res<u64> {
    progress(0, asset.size, "descargando");
    let mut resp = reqwest::blocking::Client::builder()
        .user_agent(UA)
        .build()
        .map_err(err("preparar la descarga"))?
        .get(&asset.browser_download_url)
        .send()
        .map_err(err("descargar"))?
        .error_for_status()
        .map_err(err("descargar"))?;
    let mut f = File::create(zip_path).map_err(err("crear el zip"))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut done = 0u64;
    loop {
        let n = resp.read(&mut buf).map_err(err("descargar"))?;
        if n == 0 {
            break;
        }
        f.write_all(&buf[..n]).map_err(err("guardar el zip"))?;
        hasher.update(&buf[..n]);
        done += n as u64;
        progress(done, asset.size, "descargando");
    }
    drop(f);
    let got: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if let Some(sums) = &info.sums {
        progress(done, asset.size, "comprobando SHA-256");
        let text = client()?.get(&sums.browser_download_url).send().and_then(|r| r.text()).map_err(err("leer SHA256SUMS.txt"))?;
        let want = text
            .lines()
            .find(|l| l.ends_with(&asset.name))
            .and_then(|l| l.split_whitespace().next())
            .map(|s| s.to_lowercase());
        match want {
            Some(w) if w == got => {}
            Some(_) => {
                let _ = fs::remove_file(zip_path);
                return Err("el SHA-256 del zip no coincide con el publicado: descarga descartada".into());
            }
            None => return Err("SHA256SUMS.txt no incluye este zip: no lo instalo".into()),
        }
    }
    Ok(done)
}

/// LarpCity's own migration, copy mode: the old folder keeps everything.
fn migrate_from_old(paths: &Paths, new_root: &Path, done: u64, size: u64, progress: &impl Fn(u64, u64, &str)) -> Res<()> {
    let (asset_size, new_root) = (size, new_root.to_path_buf());
    progress(done, asset_size, "trayendo partidas, ajustes y caché (copia)");
    let script = new_root.join("bin").join("update-from-old-folder.ps1");
    let out = hidden_command("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&script)
        .arg("-From")
        .arg(&paths.root)
        .args(["-Mode", "Copy", "-Yes"])
        .current_dir(&new_root)
        .output()
        .map_err(err("ejecutar update-from-old-folder.ps1"))?;
    if !out.status.success() {
        return Err(format!(
            "update-from-old-folder.ps1 falló: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    for extra in ["enhanced", "data-sandbox"] {
        let from = paths.root.join(extra);
        if from.is_dir() && !new_root.join(extra).exists() {
            copy_dir(&from, &new_root.join(extra))?;
        }
    }
    Ok(())
}

pub(crate) fn extract(zip_path: &Path, target: &Path) -> Res<()> {
    let f = File::open(zip_path).map_err(err("abrir el zip"))?;
    let mut z = zip::ZipArchive::new(f).map_err(err("leer el zip"))?;
    for i in 0..z.len() {
        let mut e = z.by_index(i).map_err(err("leer el zip"))?;
        let Some(rel) = e.enclosed_name() else { continue };
        let out = target.join(rel);
        if e.is_dir() {
            fs::create_dir_all(&out).map_err(err("descomprimir"))?;
        } else {
            if let Some(p) = out.parent() {
                fs::create_dir_all(p).map_err(err("descomprimir"))?;
            }
            let mut w = File::create(&out).map_err(err("descomprimir"))?;
            std::io::copy(&mut e, &mut w).map_err(err("descomprimir"))?;
        }
    }
    Ok(())
}

pub fn find_larp(dir: &Path) -> Option<PathBuf> {
    if dir.join("bin").join("larp.exe").is_file() {
        return Some(dir.to_path_buf());
    }
    let inner = dir.join("Larp");
    if inner.join("bin").join("larp.exe").is_file() {
        return Some(inner);
    }
    fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| p.join("bin").join("larp.exe").is_file() || is_larp_root(p))
}
