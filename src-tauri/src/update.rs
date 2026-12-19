//! LarpCity updater: official releases only, stable channel only. Since GitHub took the project
//! down (HTTP 451, Take-Two's DMCA of 15 December 2026) LarpCity publishes on its own forge,
//! git.larpcity.xyz; a mirror bot keeps a copy on git.gtahub.st, used when the forge does not answer.
//!
//! The update never writes into the current Larp folder. It extracts the new FULL zip into a
//! new folder beside it and runs that package's own update-from-old-folder.ps1 with -Mode
//! Copy, so the old folder (and its shader cache) stays exactly as it is and remains a way
//! back. The launcher's own data (enhanced\) and the sandbox profile (data-sandbox\) are
//! copied over too, since LarpCity's script does not know about them.
//!
//! Also the release model every port shares (GitHub's and Gitea's JSON have the same fields) and
//! the checked download: a file is only installed when its SHA-256 matches one its project
//! publishes (GitHub's `digest`, SHA256SUMS.txt, a line of the release notes) or one Ocaso pins.

use crate::gh::{Source, GTAHUB_CDN};
use crate::util::{copy_dir, err, ensure_not_running, hidden_command, is_larp_root, Paths, Res};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Where LarpCity publishes, in the order they are asked.
pub const LARP_SOURCES: &[Source] = &[
    Source::gitea("git.larpcity.xyz", "larpcity/larp", &[]),
    Source::gitea_copy("git.gtahub.st", "github/git.larpcity.xyz--larpcity--larp", GTAHUB_CDN),
];
pub const UA: &str = "ocaso-launcher";
/// SHA256SUMS.txt is a few lines; anything bigger is not one.
const MAX_SUMS: u64 = 65536;

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct Asset {
    pub name: String,
    pub browser_download_url: String,
    pub size: u64,
    /// "sha256:<hex>", as GitHub computes it for every release file (Gitea gives none).
    #[serde(default)]
    pub digest: Option<String>,
}

/// A release as GitHub's /repos/{repo}/releases and Gitea/Forgejo's /api/v1/repos/{repo}/releases
/// write it: the same field names, so one structure reads both.
#[derive(Deserialize, Debug)]
pub struct Release {
    pub tag_name: String,
    pub name: Option<String>,
    pub body: Option<String>,
    pub published_at: Option<String>,
    pub html_url: String,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub assets: Vec<Asset>,
    /// The source it was read from.
    #[serde(skip)]
    pub source: Option<Source>,
    /// Why it was read from a later source ("" when from the first): for the player.
    #[serde(skip)]
    pub note: String,
}

/// Reads one release from `src`'s answer. Drafts and pre-releases are refused.
pub fn parse_release(json: &str, src: &Source) -> Res<Release> {
    let mut rel: Release = serde_json::from_str(json).map_err(err(&format!("leer la respuesta de {}", src.label())))?;
    if rel.prerelease || rel.draft {
        return Err("su última versión es de prueba: no se ofrece".into());
    }
    rel.source = Some(*src);
    Ok(rel)
}

/// The latest stable release of a project, from the first of its sources that answers.
pub fn latest(sources: &[Source]) -> Res<Release> {
    let a = crate::gh::first(sources, |s| s.latest_url()).map_err(|e| if e.status == 404 { "no tiene versiones publicadas".to_string() } else { e.msg })?;
    let mut rel = parse_release(&a.body, &a.source)?;
    rel.note = a.note;
    Ok(rel)
}

/// The source among `sources` that `asset` is a release file of. Only the forges configured for a
/// port are accepted, and only their release downloads.
pub fn check_official<'a>(asset: &Asset, sources: &'a [Source]) -> Res<&'a Source> {
    sources
        .iter()
        .find(|s| s.owns_download(&asset.browser_download_url))
        .ok_or_else(|| "la descarga no apunta a las releases oficiales de ese port".to_string())
}

/// The SHA-256 a release file must have, from what its project publishes, in this order: its line
/// in SHA256SUMS.txt, a `sha256 of <file>: <hex>` line in the release notes (Darner), the digest
/// GitHub computes. `pin`: the hash Ocaso knows for a project that publishes none any more; whatever
/// is published must then agree with it. Nothing to check against: refused.
pub fn expected_sha256(asset: &Asset, sums: Option<&str>, notes: Option<&str>, pin: Option<&str>) -> Res<String> {
    let published = sums
        .and_then(|t| crate::gh::sum_for(t, &asset.name))
        .or_else(|| notes.and_then(|n| crate::gh::notes_sum_for(n, &asset.name)))
        .or_else(|| asset.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).map(|d| d.to_ascii_lowercase()));
    if let Some(p) = &published {
        if !crate::gh::is_sha256(p) {
            return Err("el SHA-256 publicado para este archivo no es válido: no lo instalo".into());
        }
    }
    match (published, pin.map(|p| p.to_ascii_lowercase())) {
        (Some(p), Some(pin)) if p != pin => Err("el SHA-256 publicado no coincide con el que Ocaso conoce para este archivo: no lo instalo".into()),
        (_, Some(pin)) if crate::gh::is_sha256(&pin) => Ok(pin),
        (Some(p), None) => Ok(p),
        _ => Err("no hay forma de comprobar el SHA-256 de este archivo (su versión no publica SHA256SUMS.txt ni su huella): no lo instalo".into()),
    }
}

/// A client for one source's release files: redirects only to that forge or its file servers.
fn download_client(src: &Source) -> Res<reqwest::blocking::Client> {
    let s = *src;
    reqwest::blocking::Client::builder()
        .user_agent(UA)
        .https_only(true)
        .connect_timeout(std::time::Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::custom(move |a| {
            if a.previous().len() > 8 || !s.may_redirect_to(a.url()) { a.error("redirección a un sitio que no es el del port") } else { a.follow() }
        }))
        .build()
        .map_err(err("preparar la descarga"))
}

/// A small text file of a release (SHA256SUMS.txt), from the source it belongs to.
pub fn fetch_text(asset: &Asset, src: &Source) -> Res<String> {
    if !src.owns_download(&asset.browser_download_url) {
        return Err("la descarga no apunta a las releases oficiales de ese port".into());
    }
    let resp = download_client(src)?.get(&asset.browser_download_url).send().and_then(|r| r.error_for_status()).map_err(err(&format!("leer {}", asset.name)))?;
    let mut buf = vec![];
    resp.take(MAX_SUMS + 1).read_to_end(&mut buf).map_err(err(&format!("leer {}", asset.name)))?;
    if buf.len() as u64 > MAX_SUMS {
        return Err(format!("{} es demasiado grande para ser una lista de SHA-256", asset.name));
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

/// The SHA-256 a port's file must have: its release's SHA256SUMS.txt (downloaded from the same
/// source), else the notes, else GitHub's digest, else `pin`.
pub fn release_sha256(rel: &Release, asset: &Asset, pin: Option<&str>) -> Res<String> {
    let src = rel.source.ok_or("no sé de dónde viene esta versión")?;
    let sums = match rel.assets.iter().find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt")) {
        Some(s) => Some(fetch_text(s, &src)?),
        None => None,
    };
    expected_sha256(asset, sums.as_deref(), rel.body.as_deref(), pin)
}

/// Downloads `asset` from `src` into `part` and checks it: its size (when published) and `want`.
/// Returns the bytes downloaded. The caller removes `part` on an error.
fn fetch_checked(asset: &Asset, src: &Source, want: &str, part: &Path, progress: &impl Fn(u64, u64, &str)) -> Res<u64> {
    if !src.owns_download(&asset.browser_download_url) {
        return Err("la descarga no apunta a las releases oficiales de ese port".into());
    }
    progress(0, asset.size, "descargando");
    let mut resp = download_client(src)?.get(&asset.browser_download_url).send().map_err(err("descargar"))?.error_for_status().map_err(err("descargar"))?;
    if !src.may_redirect_to(resp.url()) {
        return Err("la descarga acabó en un sitio que no es el del port: descartada".into());
    }
    let mut f = File::create(part).map_err(err("crear el archivo"))?;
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
    f.sync_all().map_err(err("guardar la descarga"))?;
    drop(f);
    if asset.size > 0 && done != asset.size {
        return Err(format!("{} no tiene el tamaño publicado: descarga descartada", asset.name));
    }
    progress(done, asset.size, "comprobando SHA-256");
    let got: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if !got.eq_ignore_ascii_case(want) {
        return Err("el SHA-256 no coincide con el publicado: descarga descartada".into());
    }
    Ok(done)
}

/// Downloads one release file to `dest`, checked against `want` (see `release_sha256`). Writes to
/// `dest.part` first, so a failed download never replaces anything.
pub fn download_checked(asset: &Asset, src: &Source, want: &str, dest: &Path, progress: &impl Fn(u64, u64, &str)) -> Res<()> {
    let part = dest.with_extension("part");
    let r = fetch_checked(asset, src, want, &part, progress);
    if let Err(e) = r {
        let _ = fs::remove_file(&part);
        return Err(e);
    }
    fs::rename(&part, dest).map_err(err("guardar la descarga"))?;
    Ok(())
}

/// Which LarpCity build: one per kind of graphics card, all in the same release.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Build {
    Nvidia,
    Amd,
    Arc,
}

impl Build {
    fn label(self) -> &'static str {
        match self {
            Build::Nvidia => "NVIDIA",
            Build::Amd => "AMD Radeon",
            Build::Arc => "Intel Arc",
        }
    }

    /// The build an installed LarpCity is, from the first line of its BUILD.txt
    /// ("LarpCity v1.3.0 - Windows NVIDIA (FULL)"). Unknown: NVIDIA, the only one before 1.3.1.
    pub fn of_build_line(line: &str) -> Build {
        let l = line.to_lowercase();
        if l.contains("amd") || l.contains("radeon") {
            Build::Amd
        } else if l.contains(" arc") || l.contains("-arc") {
            Build::Arc
        } else {
            Build::Nvidia
        }
    }

    /// The build for this PC's graphics card.
    pub fn for_this_pc() -> Build {
        match crate::hw_profiles::card().vendor.as_str() {
            "amd" => Build::Amd,
            "intel" => Build::Arc,
            _ => Build::Nvidia,
        }
    }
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
    /// Where it is downloaded from ("git.larpcity.xyz").
    pub forge: String,
    /// Why from there and not the first source ("" when the first answered).
    pub note: String,
    #[serde(skip)]
    source: Option<Source>,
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

/// The Windows FULL zip of `build`: names change between versions, so match on parts
/// (larp-v1.3.1-windows-FULL.zip, larp-v1.3.1-amd-windows-amd-FULL.zip, larp-v1.3.1-arc-windows-arc-FULL.zip).
fn pick_asset(assets: &[Asset], build: Build) -> Option<Asset> {
    assets
        .iter()
        .find(|a| {
            let n = a.name.to_lowercase();
            let (amd, arc) = (n.contains("amd"), n.contains("-arc") || n.contains("arc-"));
            let right = match build {
                Build::Nvidia => !amd && !arc,
                Build::Amd => amd,
                Build::Arc => arc,
            };
            n.ends_with(".zip") && n.contains("windows") && n.contains("full") && !n.contains("linux") && right
        })
        .cloned()
}

pub fn check(paths: &Paths) -> Res<UpdateInfo> {
    if paths.vodka {
        return Err("con VODKA elegido, esto es para LarpCity: VODKA se actualiza en «ports», en su tarjeta".into());
    }
    let (line, _) = crate::system::build_info(paths);
    let current = crate::system::version_of(&line);
    latest_release_for(&current, Build::of_build_line(&line))
}

/// The latest stable LarpCity release for this PC's card, compared with `current` ("" when nothing
/// is installed).
pub fn latest_release(current: &str) -> Res<UpdateInfo> {
    latest_release_for(current, Build::for_this_pc())
}

fn latest_release_for(current: &str, build: Build) -> Res<UpdateInfo> {
    let current = current.to_string();
    let rel = latest(LARP_SOURCES)?;
    Ok(info_of(rel, current, build))
}

fn info_of(rel: Release, current: String, build: Build) -> UpdateInfo {
    let newer = parse_ver(&rel.tag_name) > parse_ver(&current);
    let sums = rel.assets.iter().find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt")).cloned();
    UpdateInfo {
        current,
        latest: rel.tag_name.clone(),
        newer,
        title: rel.name.unwrap_or(rel.tag_name),
        notes: rel.body.unwrap_or_default(),
        published: rel.published_at.unwrap_or_default().chars().take(10).collect(),
        url: rel.html_url,
        asset: pick_asset(&rel.assets, build),
        sums,
        forge: rel.source.map(|s| s.label().to_string()).unwrap_or_default(),
        note: rel.note,
        source: rel.source,
    }
}

fn no_zip(build: Build) -> String {
    format!("esta versión no trae el zip FULL de Windows para {}", build.label())
}

/// Downloads, verifies (against SHA256SUMS.txt, else the SHA-256 GitHub publishes; never unchecked),
/// extracts beside the current folder and runs the package's own migration. Returns the new Larp
/// folder. A failure leaves neither the zip nor a half-made folder behind, so it can be retried.
pub fn install(paths: &Paths, info: &UpdateInfo, progress: impl Fn(u64, u64, &str)) -> Res<PathBuf> {
    ensure_not_running("actualizar LarpCity")?;
    let build = Build::of_build_line(&crate::system::build_info(paths).0);
    let asset = info.asset.clone().ok_or_else(|| no_zip(build))?;
    check_official(&asset, LARP_SOURCES)?;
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
    let made = (|| -> Res<PathBuf> {
        extract(&zip_path, &target)?;
        let new_root = find_larp(&target).ok_or("el zip no contiene una carpeta Larp válida")?;
        migrate_from_old(paths, &new_root, done, asset.size, &progress)?;
        Ok(new_root)
    })();
    let _ = fs::remove_file(&zip_path);
    if made.is_err() {
        // only the new folder: the current one was never written
        let _ = fs::remove_dir_all(&target);
    }
    let new_root = made?;
    progress(done, asset.size, "listo");
    Ok(new_root)
}

/// A fresh LarpCity in `parent\<name of the zip>` (a new port, nothing to bring over), in the build
/// for this PC's card. Returns the Larp folder inside it.
pub fn install_fresh(parent: &Path, progress: impl Fn(u64, u64, &str)) -> Res<PathBuf> {
    let info = latest_release("")?;
    let asset = info.asset.clone().ok_or_else(|| format!("la última versión no trae el zip FULL de Windows para {}", Build::for_this_pc().label()))?;
    check_official(&asset, LARP_SOURCES)?;
    fs::create_dir_all(parent).map_err(err("crear la carpeta de destino"))?;
    let stem = asset.name.trim_end_matches(".zip").to_string();
    let target = parent.join(&stem);
    if target.exists() {
        return Err(format!("ya existe {}: elige otra carpeta o añádela como port", target.display()));
    }
    let zip_path = parent.join(&asset.name);
    let done = download_verified(&info, &asset, &zip_path, &progress)?;
    progress(done, asset.size, "descomprimiendo");
    let made = extract(&zip_path, &target).and_then(|_| find_larp(&target).ok_or_else(|| "el zip no contiene una carpeta Larp válida".to_string()));
    let _ = fs::remove_file(&zip_path);
    if made.is_err() {
        let _ = fs::remove_dir_all(&target);
    }
    let root = made?;
    progress(done, asset.size, "listo");
    Ok(root)
}

/// Downloads `asset` to `zip_path` (through a .part file) and checks it against the SHA-256 the
/// release publishes (its SHA256SUMS.txt, read from the same source). Returns the bytes downloaded.
fn download_verified(info: &UpdateInfo, asset: &Asset, zip_path: &Path, progress: &impl Fn(u64, u64, &str)) -> Res<u64> {
    let src = *check_official(asset, LARP_SOURCES)?;
    if info.source.is_some_and(|s| s != src) {
        return Err("la descarga no apunta a las releases oficiales de LarpCity".into());
    }
    let sums = match &info.sums {
        Some(s) => {
            check_official(s, &[src])?;
            Some(fetch_text(s, &src)?)
        }
        None => None,
    };
    let want = expected_sha256(asset, sums.as_deref(), None, None)?;
    let part = zip_path.with_extension("zip.part");
    match fetch_checked(asset, &src, &want, &part, progress) {
        Ok(done) => {
            fs::rename(&part, zip_path).map_err(err("guardar el zip"))?;
            Ok(done)
        }
        Err(e) => {
            let _ = fs::remove_file(&part);
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(digest: Option<&str>) -> Asset {
        Asset { name: "Larp-1.2-windows-full.zip".into(), browser_download_url: String::new(), size: 0, digest: digest.map(|d| d.to_string()) }
    }

    #[test]
    fn the_zip_is_never_installed_unchecked() {
        let a = "a".repeat(64);
        let b = "B".repeat(64);
        let sums = format!("{a}  Larp-1.2-windows-full.zip\r\n{b}  otro.zip\n");
        assert_eq!(expected_sha256(&asset(None), Some(&sums), None, None).unwrap(), a);
        assert_eq!(expected_sha256(&asset(Some(&format!("sha256:{b}"))), None, None, None).unwrap(), b.to_lowercase());
        assert_eq!(expected_sha256(&asset(Some(&format!("sha256:{b}"))), Some("nada"), None, None).unwrap(), b.to_lowercase());
        assert!(expected_sha256(&asset(None), None, None, None).is_err());
        assert!(expected_sha256(&asset(None), Some("nada"), None, None).is_err());
        assert!(expected_sha256(&asset(Some("sha256:xyz")), None, None, None).is_err());
    }

    #[test]
    fn darner_from_its_notes_and_revictory_from_its_pin() {
        let darner = Asset { name: "darner.exe".into(), browser_download_url: String::new(), size: 50323968, digest: None };
        let h = "dfe3e0fd14f86529e57b4c49b3ea244df8e13edc8ba3a00cc1e81e2019b6f7d7";
        let notes = format!("- Rideshare jobs: fixed.\n\nsha256 of darner.exe: {h}\n");
        assert_eq!(expected_sha256(&darner, None, Some(&notes), None).unwrap(), h);
        assert!(expected_sha256(&darner, None, Some("an old release with no hash"), None).is_err(), "Darner's oldest releases are not installed");

        let victory = Asset { name: "victory.exe".into(), browser_download_url: String::new(), size: 117436928, digest: None };
        let pin = "955fbc6d09db554c47140f6d6755d3d81e99d77a9b0d45dc5584ff1dde7aa872";
        assert_eq!(expected_sha256(&victory, None, None, Some(pin)).unwrap(), pin);
        let with_digest = Asset { digest: Some(format!("sha256:{pin}")), ..victory.clone() };
        assert_eq!(expected_sha256(&with_digest, None, None, Some(pin)).unwrap(), pin);
        let other = Asset { digest: Some(format!("sha256:{}", "0".repeat(64))), ..victory };
        assert!(expected_sha256(&other, None, None, Some(pin)).is_err(), "a published hash that disagrees with the pin is refused");
    }

    fn larp_asset(url: &str) -> Asset {
        Asset { name: "larp-v1.3.1-windows-FULL.zip".into(), browser_download_url: url.into(), size: 1, digest: None }
    }

    #[test]
    fn only_the_configured_forges_are_official() {
        let off = check_official(&larp_asset("https://git.larpcity.xyz/larpcity/larp/releases/download/v1.3.1/larp-v1.3.1-windows-FULL.zip"), LARP_SOURCES).unwrap();
        assert_eq!(off.host, "git.larpcity.xyz");
        let copy = check_official(&larp_asset("https://git.gtahub.st/github/git.larpcity.xyz--larpcity--larp/releases/download/v1.3.1/larp-v1.3.1-windows-FULL.zip"), LARP_SOURCES).unwrap();
        assert!(copy.copy);
        for bad in [
            "https://github.com/larpcity/larp/releases/download/v1.3.1/larp-v1.3.1-windows-FULL.zip",
            "https://git.gtahub.st/someone/larp/releases/download/v1.3.1/larp-v1.3.1-windows-FULL.zip",
            "https://git.larpcity.xyz/larpcity/larp/archive/v1.3.1.zip",
            "https://lucia.st/releases/git.larpcity.xyz--larpcity--larp/v1.3.1/larp-v1.3.1-windows-FULL.zip",
            "",
        ] {
            assert!(check_official(&larp_asset(bad), LARP_SOURCES).is_err(), "{bad}");
        }
    }

    /// The release git.larpcity.xyz serves (Gitea JSON, trimmed): read into the same structures,
    /// with the zip for each card picked from the four builds.
    #[test]
    fn a_gitea_release_reads_like_a_github_one() {
        let base = "https://git.larpcity.xyz/larpcity/larp/releases/download/v1.3.1";
        let a = |n: &str, size: u64| format!(r#"{{"id":1,"name":"{n}","size":{size},"download_count":3,"created_at":"2026-12-15T16:26:41Z","uuid":"x","browser_download_url":"{base}/{n}","type":"attachment"}}"#);
        let json = format!(
            r#"{{"id":290,"tag_name":"v1.3.1","target_commitish":"","name":"LarpCity v1.3.1 - NVIDIA, AMD, Intel Arc and Linux","body":"notes","url":"https://git.larpcity.xyz/api/v1/repos/larpcity/larp/releases/290","html_url":"https://git.larpcity.xyz/larpcity/larp/releases/tag/v1.3.1","draft":false,"prerelease":false,"created_at":"2026-12-11T19:04:15Z","published_at":"2026-12-11T19:04:15Z","author":{{"login":"larpcity-admin"}},"assets":[{},{},{},{},{},{}]}}"#,
            a("SHA256SUMS.txt", 1174),
            a("larp-v1.3.1-amd-windows-amd-FULL.zip", 134476888),
            a("larp-v1.3.1-arc-windows-arc-FULL.zip", 135903790),
            a("larp-v1.3.1-linux-linux-FULL.zip", 134542175),
            a("larp-v1.3.1-windows-FULL.zip", 133940605),
            a("larp-v1.3.1-windows-UPDATE.zip", 18052269),
        );
        let rel = parse_release(&json, &LARP_SOURCES[0]).unwrap();
        assert_eq!(rel.tag_name, "v1.3.1");
        assert_eq!(rel.assets.len(), 6);
        assert!(rel.assets.iter().all(|a| a.digest.is_none()));
        let info = info_of(rel, "v1.3.0".into(), Build::Nvidia);
        assert!(info.newer);
        assert_eq!(info.forge, "git.larpcity.xyz");
        assert_eq!(info.asset.as_ref().unwrap().name, "larp-v1.3.1-windows-FULL.zip");
        assert_eq!(info.sums.as_ref().unwrap().name, "SHA256SUMS.txt");
        let rel = parse_release(&json, &LARP_SOURCES[0]).unwrap();
        assert_eq!(pick_asset(&rel.assets, Build::Amd).unwrap().name, "larp-v1.3.1-amd-windows-amd-FULL.zip");
        assert_eq!(pick_asset(&rel.assets, Build::Arc).unwrap().name, "larp-v1.3.1-arc-windows-arc-FULL.zip");
        assert!(check_official(info.asset.as_ref().unwrap(), LARP_SOURCES).is_ok());
        // A pre-release (v1.4-rc.*) is never offered.
        assert!(parse_release(&json.replace(r#""prerelease":false"#, r#""prerelease":true"#), &LARP_SOURCES[0]).is_err());
        assert_eq!(Build::of_build_line("LarpCity v1.3.0 - Windows NVIDIA (FULL)"), Build::Nvidia);
        assert_eq!(Build::of_build_line("LarpCity v1.3.1 - Windows AMD (FULL)"), Build::Amd);
        assert_eq!(Build::of_build_line("LarpCity v1.3.1 - Windows Intel Arc (FULL)"), Build::Arc);
    }

    /// The real forge: the latest LarpCity, its SHA256SUMS.txt and the hash for the NVIDIA zip.
    #[test]
    #[ignore = "reads git.larpcity.xyz"]
    fn real_larpcity_forge() {
        let rel = latest(LARP_SOURCES).unwrap();
        println!("{} de {} {}", rel.tag_name, rel.source.unwrap().host, rel.note);
        let asset = pick_asset(&rel.assets, Build::Nvidia).unwrap();
        let want = release_sha256(&rel, &asset, None).unwrap();
        println!("{} {want}", asset.name);
        assert!(crate::gh::is_sha256(&want));
        let copy = latest(&LARP_SOURCES[1..]).unwrap();
        assert_eq!(copy.tag_name, rel.tag_name, "the mirror follows the forge");
    }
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
