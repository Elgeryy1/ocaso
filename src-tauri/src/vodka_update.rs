//! VODKA's own versions, from Ocaso: what is installed, what github.com/skuza-oss/vodka has (or,
//! when GitHub fails or takes it down, its official mirror git.gtahub.st/skuza/vodka, with the same
//! files and SHA256SUMS.txt), what changed in between, and a safe move to any of them (newer, or
//! back to an older one). Also the check before playing VODKA.
//!
//! The rules are those of VODKA 0.7.5's own updater (launcher/src-tauri/src/updater.rs and
//! updater/{install,history}.rs), rewritten for Ocaso:
//! - only stable releases tagged exactly `vX.Y.Z`, never drafts or pre-releases (history.rs:8-11,
//!   60-65). VODKA publishes no other channel.
//! - the package is vodka-win64.zip, checked against the release's SHA256SUMS.txt, its size and
//!   the SHA-256 GitHub reports for it (the mirror reports none), before anything is unpacked
//!   (updater.rs:73-78, 232-253, 331-450; history.rs:76-99). A download that fails on one source is
//!   tried again, same version, from the other.
//! - only what VODKA's own updater takes from the zip is installed: vodka.exe, vodka-launcher.exe,
//!   their docs and licences, and shader-replace\ (updater.rs:452-532). Saves and settings.ini
//!   (data\), bindings.ini, mods, the shader cache (cache\), Ocaso's enhanced\ and the runtime
//!   folders (dlss\, streamline\...) are never touched.
//! - going back is allowed to v0.4.15 and later (history.rs:5-21). Every package, newer or older,
//!   must have its two programs carry the same build stamp and its launcher report the release's
//!   version (VODKA checks this for rollbacks, history.rs:166-223; Ocaso for every install).
//!
//! Every move is a transaction. The zip is downloaded and checked in a temporary folder, unpacked
//! into a staging folder inside VODKA's folder (same disk: every swap is a rename), and only then
//! are files swapped one by one, vodka.exe first. Each file replaced goes to
//! `version-anterior-<old>` first; shader files of the old version the new one does not bring are
//! moved there too (never deleted). If any step fails, every move is undone. The folder stays,
//! with a list of what changed (`ocaso-deshacer.json`), so the move can be undone later without
//! downloading anything.

use crate::gh::{Source, GTAHUB_CDN};
use crate::util::{err, Paths, Profile, Res};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// The repository skuza-oss/vodka (updater.rs:24, :61, :68), then VODKA's own mirror, used when
/// GitHub fails (no network, 5xx, a legal block).
pub const VODKA_SOURCES: &[Source] = &[Source::github("skuza-oss/vodka"), Source::gitea("git.gtahub.st", "skuza/vodka", GTAHUB_CDN)];
/// updater.rs:73-74
pub const ZIP: &str = "vodka-win64.zip";
const SUMS: &str = "SHA256SUMS.txt";
/// updater.rs:77-78; history.rs:97 (SHA256SUMS.txt up to 64 KiB)
const MAX_ZIP: u64 = 256 * 1024 * 1024;
const MAX_MEMBER: u64 = 128 * 1024 * 1024;
const MAX_SUMS: u64 = 65536;
/// history.rs:6: the first release whose two programs share a build stamp.
const FIRST_PAIRED: [u64; 3] = [0, 4, 15];
/// The release Ocaso's VODKA support follows (settings, runtimes, launch).
pub const KNOWN: &str = "v0.8.1";
/// What Ocaso writes: the list of a move, in its backup folder, and the files of the version in
/// place, beside vodka.exe.
const UNDO_FILE: &str = "ocaso-deshacer.json";
const UNDONE_FILE: &str = "ocaso-deshecho.json";
const RECORD_FILE: &str = "ocaso-vodka.json";
const BACKUP_PREFIX: &str = "version-anterior-";
const STAGING_PREFIX: &str = ".ocaso-nueva-";
const LAUNCHER: &str = "vodka-launcher.exe";
/// pcsetup.rs:29: the one shader file shipped in a subfolder.
const SHADOW_OD: &str = "191ecaed66eea3b1.compute.dxil";

// ---------- versions ----------

/// `vX.Y.Z` exactly, as VODKA accepts a release tag (history.rs:8-11).
fn stable(tag: &str) -> Option<[u64; 3]> {
    let rest = tag.strip_prefix('v')?;
    let mut it = rest.split('.');
    let mut v = [0u64; 3];
    for slot in &mut v {
        let part = it.next()?;
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) || (part.len() > 1 && part.starts_with('0')) {
            return None;
        }
        *slot = part.parse().ok()?;
    }
    it.next().is_none().then_some(v)
}

fn tag_of(v: [u64; 3]) -> String {
    format!("v{}.{}.{}", v[0], v[1], v[2])
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn sha256_file(p: &Path) -> Res<String> {
    let mut f = File::open(p).map_err(err(&format!("leer {}", p.display())))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).map_err(err("leer un archivo"))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex(&h.finalize()))
}

/// The version a VODKA launcher reports in its VS_VERSION_INFO block: the key, its padding and
/// VS_FIXEDFILEINFO (signature 0xFEEF04BD, struct version 1.0, then the file version), the layout
/// VODKA itself checks (history.rs:206-221).
fn launcher_version(bytes: &[u8]) -> Option<[u64; 3]> {
    let key: Vec<u8> = "VS_VERSION_INFO".encode_utf16().flat_map(|c| c.to_le_bytes()).chain([0u8; 4]).collect();
    let head: [u8; 8] = [0xbd, 0x04, 0xef, 0xfe, 0x00, 0x00, 0x01, 0x00];
    let mut from = 0;
    while let Some(i) = find(&bytes[from..], &key).map(|i| i + from) {
        let at = i + key.len();
        if bytes.len() >= at + 16 && bytes[at..at + 8] == head {
            let word = |o: usize| u32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);
            let (ms, ls) = (word(at + 8), word(at + 12));
            return Some([(ms >> 16) as u64, (ms & 0xffff) as u64, (ls >> 16) as u64]);
        }
        from = i + 1;
    }
    None
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

/// The build stamp both programs of one VODKA package carry: `VODKA-BUILD-ID:` and 12 hex
/// digits, `-`, 14 digits, `;` (history.rs:168-191). None when it is missing or two differ.
fn build_stamp(bytes: &[u8]) -> Option<Vec<u8>> {
    if !bytes.starts_with(b"MZ") {
        return None;
    }
    const TAG: &[u8] = b"VODKA-BUILD-ID:";
    let mut found: Option<&[u8]> = None;
    let mut from = 0;
    while let Some(i) = find(&bytes[from..], TAG).map(|i| i + from) {
        let id = bytes.get(i + TAG.len()..i + TAG.len() + 28);
        if let Some(id) = id {
            let ok = id[..12].iter().all(u8::is_ascii_hexdigit) && id[12] == b'-' && id[13..27].iter().all(u8::is_ascii_digit) && id[27] == b';';
            if ok {
                if found.is_some_and(|f| f != id) {
                    return None;
                }
                found = Some(id);
            }
        }
        from = i + 1;
    }
    found.map(<[u8]>::to_vec)
}

/// The version of the VODKA installed in `root`, read from its launcher (cached by size and date:
/// the file is read once per change).
pub fn installed_version(root: &Path) -> Option<String> {
    use std::collections::HashMap;
    use std::sync::Mutex;
    static SEEN: Mutex<Option<HashMap<PathBuf, (u64, Option<std::time::SystemTime>, Option<String>)>>> = Mutex::new(None);
    let exe = root.join(LAUNCHER);
    let meta = fs::metadata(&exe).ok()?;
    let stamp = (meta.len(), meta.modified().ok());
    if let Some((len, when, v)) = SEEN.lock().unwrap().get_or_insert_with(HashMap::new).get(&exe) {
        if (*len, *when) == stamp {
            return v.clone();
        }
    }
    let v = fs::read(&exe).ok().and_then(|b| launcher_version(&b)).map(tag_of);
    SEEN.lock().unwrap().get_or_insert_with(HashMap::new).insert(exe, (stamp.0, stamp.1, v.clone()));
    v
}

// ---------- releases ----------

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    published_at: Option<String>,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<crate::update::Asset>,
}

/// What a release says about the shader cache, read from its own notes.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Cache {
    /// "keeps" (its notes say no shader rebuild), "once" (they say shaders are translated again
    /// once), "partial" (only the shaders that changed are prepared again, on the first start),
    /// "unknown" (they say nothing Ocaso recognises).
    pub kind: &'static str,
    /// The release that says it, and its words.
    pub tag: String,
    pub quote: String,
}

/// One published version Ocaso can install.
#[derive(Serialize, Clone)]
pub struct Release {
    pub tag: String,
    pub title: String,
    pub published: String,
    pub url: String,
    pub notes: String,
    /// vodka-win64.zip, in bytes.
    pub size: u64,
    pub cache: Cache,
    /// Where it is read and downloaded from ("GitHub", "git.gtahub.st").
    pub from: String,
    #[serde(skip)]
    zip: crate::update::Asset,
    #[serde(skip)]
    sums: crate::update::Asset,
    #[serde(skip)]
    source: Source,
}

/// Phrases of VODKA's release notes (CHANGELOG.md, 0.4.x to 0.8.1, and the GitHub release bodies)
/// that say a shader rebuild happens once after the update...
const REBUILD_ONCE: &[&str] = &[
    "one-time shader translation and pipeline rebuild", // 0.7.7 (GitHub release body, cache notice)
    "allow one shader translation pass",                // 0.7.7 (CHANGELOG.md:74 at v0.8.1)
    "rebuilds cpu shader translations once",          // 0.7.2 (CHANGELOG.md:89)
    "shader translations rebuild once",               // 0.7.1 (CHANGELOG.md:221)
    "translations will rebuild once",                 // 0.7.0 (CHANGELOG.md:256)
    "refreshes the cpu shader cache once",            // 0.7.1 (CHANGELOG.md:199)
    "re-translation",                                 // 0.5.x (CHANGELOG.md:406, :456)
    "re-translate once",                              // 0.4.0 (CHANGELOG.md:727)
    "shader cache will rebuild once",                 // 0.5.0 (CHANGELOG.md:540)
];
/// ...that only the shaders that changed are prepared again on the first start (the cache stays)...
const PARTIAL: &[&str] = &[
    "first-launch pass to prepare the changed shaders", // 0.8.0 (CHANGELOG.md:13 at v0.8.1)
];
/// ...or that none does.
const NO_REBUILD: &[&str] = &[
    "zero shader or runtime changes", // 0.8.1 (CHANGELOG.md:5 at v0.8.1)
    "zero full shader rebuild", // 0.7.3-0.7.5 (CHANGELOG.md:5, :14, :46)
    "zero-rebuild",             // 0.7.3, 0.7.4 titles
    "no shader recompile",      // 0.5.1, 0.5.4 titles
    "no full shader recompile", // 0.5.2 title
    "0% shader",                // 0.3.x-0.4.x titles ("0% Shader & PSO Cache Impact")
];

fn cache_from_notes(tag: &str, notes: &str) -> Cache {
    let hit = |phrases: &[&str]| {
        notes.lines().find(|l| {
            let low = l.to_lowercase();
            phrases.iter().any(|p| low.contains(p))
        })
    };
    let quote = |l: &str| {
        let t = l.trim_start_matches('\u{feff}').trim().trim_start_matches(['#', '-', '*', '>', ' ']).replace("**", "");
        if t.chars().count() > 260 { format!("{}…", t.chars().take(260).collect::<String>()) } else { t }
    };
    if let Some(l) = hit(REBUILD_ONCE) {
        Cache { kind: "once", tag: tag.into(), quote: quote(l) }
    } else if let Some(l) = hit(PARTIAL) {
        Cache { kind: "partial", tag: tag.into(), quote: quote(l) }
    } else if let Some(l) = hit(NO_REBUILD) {
        Cache { kind: "keeps", tag: tag.into(), quote: quote(l) }
    } else {
        Cache { kind: "unknown", tag: tag.into(), quote: String::new() }
    }
}

/// What a move through `steps` (the releases after the installed one, up to the target) does to
/// the shader cache: every step in between counts (0.7.5 to 0.8.1 goes through 0.7.7, which
/// translates once), the heaviest wins: a rebuild if any of them says so, then a partial pass,
/// then a step whose notes say nothing; kept only if every one says so.
fn cache_through(steps: &[Release]) -> Cache {
    for kind in ["once", "partial"] {
        if let Some(r) = steps.iter().find(|r| r.cache.kind == kind) {
            return r.cache.clone();
        }
    }
    match steps.iter().find(|r| r.cache.kind == "unknown") {
        Some(r) => r.cache.clone(),
        None => steps.first().map(|r| r.cache.clone()).unwrap_or(Cache { kind: "unknown", tag: String::new(), quote: String::new() }),
    }
}

/// A release as VODKA's own updater accepts it (history.rs:60-99): stable, its page and files
/// where they should be, one vodka-win64.zip and one SHA256SUMS.txt of sane sizes.
fn accept(r: GhRelease, src: &Source) -> Option<Release> {
    if r.draft || r.prerelease {
        return None;
    }
    stable(&r.tag_name)?;
    let tag = r.tag_name.as_str();
    let page = src.releases_page();
    if r.html_url != format!("{page}/tag/{tag}") {
        return None;
    }
    let one = |name: &str| -> Option<crate::update::Asset> {
        let mut m = r.assets.iter().filter(|a| a.name.eq_ignore_ascii_case(name));
        let a = m.next()?;
        (m.next().is_none() && a.name == name && a.browser_download_url == format!("{page}/download/{tag}/{name}")).then(|| a.clone())
    };
    let zip = one(ZIP)?;
    let sums = one(SUMS)?;
    if !(1..=MAX_ZIP).contains(&zip.size) || !(1..=MAX_SUMS).contains(&sums.size) {
        return None;
    }
    let notes = r.body.unwrap_or_default();
    Some(Release {
        tag: tag.to_string(),
        title: r.name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| tag.to_string()),
        published: r.published_at.unwrap_or_default().chars().take(10).collect(),
        url: r.html_url.clone(),
        cache: cache_from_notes(tag, &notes),
        notes,
        size: zip.size,
        from: src.label().to_string(),
        zip,
        sums,
        source: *src,
    })
}

fn parse_releases(json: &str, src: &Source) -> Res<Vec<Release>> {
    let all: Vec<GhRelease> = serde_json::from_str(json).map_err(err(&format!("leer la lista de versiones de {}", src.label())))?;
    let mut out: Vec<Release> = all.into_iter().filter_map(|r| accept(r, src)).collect();
    out.sort_by_key(|r| std::cmp::Reverse(stable(&r.tag)));
    out.dedup_by(|a, b| a.tag == b.tag);
    Ok(out)
}

/// VODKA's stable releases, newest first (the last 100, as its own launcher lists them:
/// history.rs:150-156), from GitHub or else its mirror. Read through gh.rs: cached, and the cache
/// is used when neither can answer.
pub fn releases() -> Res<Vec<Release>> {
    releases_noted().map(|(list, _)| list)
}

/// `releases`, and why they come from the mirror ("" when from GitHub).
fn releases_noted() -> Res<(Vec<Release>, String)> {
    let a = crate::gh::first(VODKA_SOURCES, |s| s.list_url(100)).map_err(|e| e.msg)?;
    Ok((parse_releases(&a.body, &a.source)?, a.note))
}

/// The releases one source lists (to download a version again from the other source).
fn releases_on(src: &Source) -> Res<Vec<Release>> {
    let a = crate::gh::first(std::slice::from_ref(src), |s| s.list_url(100)).map_err(|e| e.msg)?;
    parse_releases(&a.body, &a.source)
}

// ---------- what the player sees ----------

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Undo {
    /// The version before the move and the one it brought.
    pub from: String,
    pub to: String,
    pub when: String,
    /// The backup folder, under VODKA's folder.
    pub folder: String,
    /// Files the move put in place (relative, with `/`).
    pub placed: Vec<String>,
    /// Of those, the ones that replaced a file now kept in the folder.
    pub had: Vec<String>,
    /// Files the move took out without a replacement (old shader files), kept in the folder.
    pub retired: Vec<String>,
}

#[derive(Serialize)]
pub struct Versions {
    /// "v0.7.5", or "" when Ocaso cannot tell.
    pub installed: String,
    /// Read from vodka-launcher.exe itself (otherwise, what Ocaso recorded when it installed it).
    pub from_exe: bool,
    pub known: &'static str,
    pub latest: Option<Release>,
    pub newer: bool,
    /// The versions after the installed one, up to the latest, newest first: the changes.
    pub between: Vec<Release>,
    /// What updating to the latest does to the shader cache.
    pub cache: Cache,
    /// Download size of the latest.
    pub size: u64,
    /// The versions it can go back to (v0.4.15 and later, older than the installed one).
    pub older: Vec<Release>,
    /// The last move, when it can be undone here.
    pub undo: Option<Undo>,
    /// Why GitHub could not be read ("" when it could).
    pub error: String,
    /// Why the versions come from VODKA's mirror and not GitHub ("" when from GitHub).
    pub note: String,
}

/// The installed version: the launcher's own, else what Ocaso recorded, else the port's tag.
fn installed(root: &Path, stored: &str) -> (String, bool) {
    if let Some(v) = installed_version(root) {
        return (v, true);
    }
    if let Some(r) = read_record(root) {
        return (r.version, false);
    }
    (if stable(stored).is_some() { stored.to_string() } else { String::new() }, false)
}

pub fn versions(root: &Path, stored: &str) -> Versions {
    let (inst, from_exe) = installed(root, stored);
    let undo = last_undo(root).filter(|u| u.to == inst || inst.is_empty());
    let mut out = Versions {
        installed: inst.clone(),
        from_exe,
        known: KNOWN,
        latest: None,
        newer: false,
        between: vec![],
        cache: Cache { kind: "unknown", tag: String::new(), quote: String::new() },
        size: 0,
        older: vec![],
        undo,
        error: String::new(),
        note: String::new(),
    };
    match releases_noted() {
        Ok((list, note)) => {
            out.note = note;
            fill(&mut out, list)
        }
        Err(e) => out.error = e,
    }
    out
}

fn fill(out: &mut Versions, list: Vec<Release>) {
    let now = stable(&out.installed);
    out.latest = list.first().cloned();
    if let Some(l) = &out.latest {
        out.size = l.size;
        out.newer = now.is_none_or(|n| stable(&l.tag) > Some(n));
    }
    out.between = list.iter().filter(|r| now.is_none_or(|n| stable(&r.tag) > Some(n))).cloned().collect();
    if now.is_none() {
        // Unknown version: show the latest one's notes alone.
        out.between.truncate(1);
    }
    out.cache = cache_through(&out.between);
    out.older = list.into_iter().filter(|r| now.is_some_and(|n| stable(&r.tag).is_some_and(|v| v >= FIRST_PAIRED && v < n))).collect();
}

// ---------- download ----------

/// Downloads `asset` of release `tag` from `src` into `dest`, at most `cap` bytes; returns its
/// SHA-256. Redirects only to that source's own file servers (updater.rs:255-269).
fn fetch(asset: &crate::update::Asset, src: &Source, tag: &str, dest: &Path, cap: u64, progress: &dyn Fn(u64, u64, &str), stage: &str) -> Res<String> {
    if asset.browser_download_url != format!("{}/download/{tag}/{}", src.releases_page(), asset.name) || !src.owns_download(&asset.browser_download_url) {
        return Err("la descarga no apunta a las releases oficiales de VODKA".into());
    }
    let s = *src;
    let client = reqwest::blocking::Client::builder()
        .user_agent(crate::update::UA)
        .https_only(true)
        .connect_timeout(std::time::Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::custom(move |a| {
            if a.previous().len() > 8 || !s.may_redirect_to(a.url()) { a.error("redirección a un sitio que no es el de VODKA") } else { a.follow() }
        }))
        .build()
        .map_err(err("preparar la descarga"))?;
    let mut resp = client.get(&asset.browser_download_url).send().map_err(err("descargar")).and_then(|r| r.error_for_status().map_err(err("descargar")))?;
    if !src.may_redirect_to(resp.url()) {
        return Err("la descarga acabó en un sitio que no es el de VODKA: descartada".into());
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
        if done > cap {
            return Err(format!("{} es más grande de lo que VODKA permite: descarga descartada", asset.name));
        }
        f.write_all(&buf[..n]).map_err(err("guardar la descarga"))?;
        h.update(&buf[..n]);
        progress(done, asset.size, stage);
    }
    f.sync_all().map_err(err("guardar la descarga"))?;
    if done != asset.size {
        return Err(format!("{} no tiene el tamaño publicado: descarga descartada", asset.name));
    }
    let got = hex(&h.finalize());
    if let Some(d) = asset.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")) {
        if !d.eq_ignore_ascii_case(&got) {
            return Err(format!("{} no coincide con el SHA-256 que publica GitHub: descarga descartada", asset.name));
        }
    }
    Ok(got)
}

/// Downloads release `rel`'s SHA256SUMS.txt and vodka-win64.zip into `temp`, and checks the zip
/// against it. Returns the zip and its SHA-256.
fn fetch_package_from(rel: &Release, temp: &Path, progress: &dyn Fn(u64, u64, &str)) -> Res<(PathBuf, String)> {
    let sums = temp.join(SUMS);
    fetch(&rel.sums, &rel.source, &rel.tag, &sums, MAX_SUMS, progress, "descargando SHA256SUMS.txt")?;
    let text = fs::read_to_string(&sums).map_err(err("leer SHA256SUMS.txt"))?;
    let want = checksum_for(&text, ZIP).ok_or("SHA256SUMS.txt no incluye vodka-win64.zip: no lo instalo")?;
    let zip = temp.join(ZIP);
    let got = fetch(&rel.zip, &rel.source, &rel.tag, &zip, MAX_ZIP, progress, "descargando")?;
    if !got.eq_ignore_ascii_case(&want) {
        return Err("el zip no coincide con el SHA-256 de SHA256SUMS.txt: descarga descartada, no se ha cambiado nada".into());
    }
    Ok((zip, want))
}

/// `fetch_package_from`, and when it fails, the same version from VODKA's other source (each one
/// checked against its own SHA256SUMS.txt).
fn fetch_package(rel: &Release, temp: &Path, progress: &dyn Fn(u64, u64, &str)) -> Res<(PathBuf, String)> {
    let mut why = match fetch_package_from(rel, temp, progress) {
        Ok(p) => return Ok(p),
        Err(e) => e,
    };
    for src in VODKA_SOURCES.iter().filter(|s| **s != rel.source) {
        let Some(other) = releases_on(src).ok().and_then(|l| l.into_iter().find(|r| r.tag == rel.tag)) else { continue };
        match fetch_package_from(&other, temp, progress) {
            Ok(p) => return Ok(p),
            Err(e) => why = format!("{why}; {}: {e}", src.label()),
        }
    }
    Err(why)
}

/// The SHA-256 SHA256SUMS.txt gives for `name` (`<hash>  <name>`, the name maybe with `*` or a
/// folder before it; updater.rs:232-253).
fn checksum_for(sums: &str, name: &str) -> Option<String> {
    crate::gh::sum_for(sums, name)
}

// ---------- the package ----------

/// Shader file names VODKA ships: `<16 hex>.<compute|pixel|vertex|mesh>.<ext>` in lower case
/// (pcsetup/shaders.rs:27-38), with the extensions its updater accepts (updater.rs:456-481).
fn shader_name(name: &str) -> bool {
    let mut parts = name.split('.');
    let (Some(hash), Some(stage), Some(ext), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else { return false };
    hash.len() == 16
        && hash.bytes().all(|b| b.is_ascii_hexdigit())
        && matches!(stage, "compute" | "pixel" | "vertex" | "mesh")
        && !name.bytes().any(|b| b.is_ascii_uppercase())
        && matches!(
            ext,
            "dxil" | "views" | "interface" | "cbvs" | "srvs" | "tsrvs" | "tuavs" | "uavs" | "samplers" | "roots" | "bindings" | "meta" | "manifest" | "json" | "toml" | "txt" | "cfg"
        )
}

/// The zip entries Ocaso installs, as VODKA's updater allows them (updater.rs:485-532); the path
/// with `/`. Anything else in the zip is left out.
fn allowed_entry(raw: &str) -> Option<String> {
    let norm = raw.replace('\\', "/");
    let norm = norm.trim_start_matches("./");
    if norm.is_empty() || norm.ends_with('/') {
        return None;
    }
    let parts: Vec<&str> = norm.split('/').collect();
    if parts.iter().any(|p| p.is_empty() || *p == "." || *p == ".." || p.contains(':')) {
        return None;
    }
    let ok = match parts.as_slice() {
        [f] => matches!(*f, "vodka.exe" | "larp.exe" | "vodka-launcher.exe" | "LICENSE" | "README.md" | "CHANGELOG.md"),
        ["linux", f] => matches!(*f, "setup.sh" | "run.sh" | "common.sh" | "README.md"),
        ["scripts", "get-runtimes.ps1"] => true,
        // updater.rs (v0.8.1): the overlay's font licence and NVIDIA Image Scaling's.
        ["licenses", f] => matches!(*f, "D3D12MA-LICENSE.txt" | "D3D12MA-NOTICES.txt" | "VI-Ultrawide-CREDITS.txt" | "Archivo-OFL.txt" | "NIS-LICENSE.txt"),
        ["shader-replace", f] => shader_name(f),
        ["shader-replace", "nvidia-od", f] => *f == SHADOW_OD,
        _ => false,
    };
    ok.then(|| parts.join("/"))
}

/// A package unpacked and checked in a staging folder, ready to be put in place.
struct Staged {
    dir: PathBuf,
    /// Every file, relative with `/`.
    files: Vec<String>,
    /// Its shader-replace files, relative to shader-replace, lower case.
    shaders: BTreeSet<String>,
}

/// Unpacks the allowed entries of `zip` into `dir` and checks the package the way VODKA does
/// (install.rs:11-105, updater.rs:537-559): vodka.exe and vodka-launcher.exe there and not empty,
/// no entry twice, sizes within limits, every shader-replace entry a VODKA shader name, not empty,
/// and every declaration beside its .dxil. With `pair`, both programs must carry the same build
/// stamp and the launcher must report that version (history.rs:200-223).
fn unpack(zip: &Path, dir: &Path, pair: Option<[u64; 3]>) -> Res<Staged> {
    let mut z = zip::ZipArchive::new(File::open(zip).map_err(err("abrir el zip"))?).map_err(err("leer el zip"))?;
    let mut files = vec![];
    let mut seen = BTreeSet::new();
    let mut shaders = BTreeSet::new();
    let mut budget = MAX_ZIP;
    for i in 0..z.len() {
        let mut e = z.by_index(i).map_err(err("leer el zip"))?;
        if e.is_dir() {
            continue;
        }
        let raw = e.name().replace('\\', "/");
        let Some(rel) = allowed_entry(&raw) else {
            if raw.trim_start_matches("./").starts_with("shader-replace/") {
                return Err(format!("el paquete trae un archivo de shaders que VODKA no admite ({raw}): no lo instalo"));
            }
            continue;
        };
        if !seen.insert(rel.to_ascii_lowercase()) {
            return Err(format!("el paquete trae {rel} dos veces: no lo instalo"));
        }
        let size = e.size();
        if size > MAX_MEMBER.min(budget) {
            return Err(format!("{rel} es más grande de lo que VODKA permite: no lo instalo"));
        }
        let out = dir.join(&rel);
        fs::create_dir_all(out.parent().unwrap_or(dir)).map_err(err("descomprimir"))?;
        let mut w = File::create(&out).map_err(err("descomprimir"))?;
        let n = std::io::copy(&mut (&mut e).take(size + 1), &mut w).map_err(err("descomprimir"))?;
        if n != size {
            return Err(format!("{rel} no tiene el tamaño que dice el zip: no lo instalo"));
        }
        budget -= n;
        if let Some(s) = rel.strip_prefix("shader-replace/") {
            if n == 0 {
                return Err(format!("{rel} está vacío: no lo instalo"));
            }
            shaders.insert(s.to_string());
        }
        if matches!(rel.as_str(), "vodka.exe" | "larp.exe" | LAUNCHER) && n == 0 {
            return Err(format!("{rel} está vacío en el paquete: no lo instalo"));
        }
        files.push(rel);
    }
    if !files.iter().any(|f| f == "vodka.exe") || !files.iter().any(|f| f == LAUNCHER) {
        return Err("el paquete no trae vodka.exe y vodka-launcher.exe: no lo instalo".into());
    }
    if shaders.is_empty() {
        return Err("el paquete no trae la carpeta shader-replace: no lo instalo".into());
    }
    for s in &shaders {
        if s.contains('/') {
            continue;
        }
        let dxil = format!("{}.dxil", s.rsplitn(2, '.').nth(1).unwrap_or(s));
        if !shaders.contains(&dxil) {
            return Err(format!("el paquete trae shader-replace/{s} sin su .dxil: no lo instalo"));
        }
    }
    if let Some(v) = pair {
        let core = fs::read(dir.join("vodka.exe")).map_err(err("leer vodka.exe"))?;
        let launcher = fs::read(dir.join(LAUNCHER)).map_err(err("leer vodka-launcher.exe"))?;
        match (build_stamp(&core), build_stamp(&launcher)) {
            (Some(a), Some(b)) if a == b => {}
            _ => return Err("vodka.exe y vodka-launcher.exe de ese paquete no son de la misma compilación: no lo instalo".into()),
        }
        if launcher_version(&launcher) != Some(v) {
            return Err(format!("el vodka-launcher.exe del paquete no dice ser la {}: no lo instalo", tag_of(v)));
        }
    }
    // vodka.exe first (if the game holds it, nothing else has moved yet; install.rs:81-88),
    // the launcher last.
    files.sort_by_key(|f| (f != "vodka.exe", f == LAUNCHER, f.clone()));
    Ok(Staged { dir: dir.to_path_buf(), files, shaders })
}

/// A file or folder Ocaso must not replace: a link or junction (install.rs:112-136).
fn linked(p: &Path) -> bool {
    let Ok(m) = fs::symlink_metadata(p) else { return false };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    m.file_type().is_symlink()
}

fn rel_path(base: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(base.to_path_buf(), |p, part| p.join(part))
}

fn move_file(from: &Path, to: &Path) -> Res<()> {
    if let Some(p) = to.parent() {
        fs::create_dir_all(p).map_err(err("crear una carpeta"))?;
    }
    fs::rename(from, to).map_err(|e| format!("mover {} a {}: {e}", from.display(), to.display()))
}

/// What a move did, step by step, so it can be undone.
enum Step {
    /// `rel` placed; `had` = what was there went to the backup folder.
    Placed { rel: String, had: bool },
    /// `rel` moved to the backup folder with nothing in its place.
    Retired { rel: String },
}

/// Puts back what `steps` changed, newest first. `aside` gets the files that were placed.
fn revert(root: &Path, backup: &Path, aside: &Path, steps: &[Step]) -> Vec<String> {
    let mut failed = vec![];
    for s in steps.iter().rev() {
        let r = match s {
            Step::Placed { rel, had } => {
                let here = rel_path(root, rel);
                let mut r = if here.exists() { move_file(&here, &rel_path(aside, rel)) } else { Ok(()) };
                if r.is_ok() && *had {
                    r = move_file(&rel_path(backup, rel), &here);
                }
                r
            }
            Step::Retired { rel } => move_file(&rel_path(backup, rel), &rel_path(root, rel)),
        };
        if let Err(e) = r {
            failed.push(e);
        }
    }
    failed
}

/// The shader files in place that a package with `keep` does not have: VODKA shader names only
/// (anything else in shader-replace\ is not VODKA's to retire).
fn stale_shaders(root: &Path, keep: &BTreeSet<String>) -> Vec<String> {
    let dir = root.join("shader-replace");
    let mut out = vec![];
    for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if e.file_type().is_ok_and(|t| t.is_file()) && shader_name(&name.to_ascii_lowercase()) && !keep.contains(&name.to_ascii_lowercase()) {
            out.push(format!("shader-replace/{name}"));
        }
    }
    for e in fs::read_dir(dir.join("nvidia-od")).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let rel = format!("nvidia-od/{}", name.to_ascii_lowercase());
        if e.file_type().is_ok_and(|t| t.is_file()) && shader_name(&name.to_ascii_lowercase()) && !keep.contains(&rel) {
            out.push(format!("shader-replace/nvidia-od/{name}"));
        }
    }
    out.sort();
    out
}

/// Puts `staged` in place in `root`. What it replaces or retires goes to `backup`. Any failure
/// puts everything back. `fault` is called before each step (tests make it fail on purpose).
fn apply(root: &Path, staged: &Staged, backup: &Path, fault: &dyn Fn(usize) -> Res<()>) -> Res<Vec<Step>> {
    let mut steps: Vec<Step> = vec![];
    let result = (|| -> Res<()> {
        for (i, rel) in staged.files.iter().enumerate() {
            fault(i)?;
            let here = rel_path(root, rel);
            if linked(&here) || here.parent().is_some_and(linked) {
                return Err(format!("{} es un enlace: no lo sustituyo", here.display()));
            }
            let had = match fs::symlink_metadata(&here) {
                Ok(m) if m.is_dir() => return Err(format!("{} es una carpeta: no la sustituyo", here.display())),
                Ok(_) => {
                    move_file(&here, &rel_path(backup, rel))?;
                    true
                }
                Err(_) => false,
            };
            if let Err(e) = move_file(&rel_path(&staged.dir, rel), &here) {
                if had {
                    let _ = move_file(&rel_path(backup, rel), &here);
                }
                return Err(e);
            }
            steps.push(Step::Placed { rel: rel.clone(), had });
        }
        for (i, rel) in stale_shaders(root, &staged.shaders).into_iter().enumerate() {
            fault(staged.files.len() + i)?;
            move_file(&rel_path(root, &rel), &rel_path(backup, &rel))?;
            steps.push(Step::Retired { rel });
        }
        Ok(())
    })();
    match result {
        Ok(()) => Ok(steps),
        Err(e) => {
            let failed = revert(root, backup, &staged.dir.join(".deshecho"), &steps);
            if failed.is_empty() {
                // Everything went back: the backup folder holds nothing worth keeping.
                if !has_files(backup) {
                    let _ = fs::remove_dir_all(backup);
                }
                Err(format!("no se pudo cambiar la versión de VODKA, queda como estaba: {e}"))
            } else {
                Err(format!(
                    "no se pudo cambiar la versión de VODKA ({e}) y no todo ha vuelto a su sitio: {}. Las copias están en {}",
                    failed.join("; "),
                    backup.display()
                ))
            }
        }
    }
}

fn has_files(p: &Path) -> bool {
    fs::read_dir(p).map(|d| d.flatten().any(|e| if e.path().is_dir() { has_files(&e.path()) } else { true })).unwrap_or(false)
}

fn undo_of(steps: &[Step], from: &str, to: &str, folder: &str) -> Undo {
    let mut u = Undo { from: from.into(), to: to.into(), when: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(), folder: folder.into(), ..Default::default() };
    for s in steps {
        match s {
            Step::Placed { rel, had } => {
                u.placed.push(rel.clone());
                if *had {
                    u.had.push(rel.clone());
                }
            }
            Step::Retired { rel } => u.retired.push(rel.clone()),
        }
    }
    u
}

/// A backup folder name not in use yet.
fn new_backup(root: &Path, label: &str) -> PathBuf {
    let clean: String = label.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' { c } else { '-' }).collect();
    let first = root.join(format!("{BACKUP_PREFIX}{clean}"));
    if !first.exists() {
        return first;
    }
    root.join(format!("{BACKUP_PREFIX}{clean}-{}", crate::util::stamp()))
}

/// Ocaso's record of the VODKA in place: its version and each of its files' SHA-256.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Record {
    pub version: String,
    pub when: String,
    /// (relative path with `/`, size, SHA-256)
    pub files: Vec<(String, u64, String)>,
}

pub fn read_record(root: &Path) -> Option<Record> {
    serde_json::from_slice(&fs::read(root.join(RECORD_FILE)).ok()?).ok()
}

/// Records the package files now in `root` as `version`.
fn write_record(root: &Path, version: &str, files: &[String]) -> Res<()> {
    let mut rec = Record { version: version.into(), when: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(), files: vec![] };
    for rel in files {
        let p = rel_path(root, rel);
        if let Ok(m) = fs::metadata(&p) {
            rec.files.push((rel.clone(), m.len(), sha256_file(&p)?));
        }
    }
    let json = serde_json::to_vec_pretty(&rec).map_err(err("guardar la lista de archivos"))?;
    crate::util::write_atomic(&root.join(RECORD_FILE), &json)
}

/// The package files in place now: what the record lists, plus the programs and shaders.
fn package_files(root: &Path) -> Vec<String> {
    let mut set: BTreeSet<String> = read_record(root).map(|r| r.files.into_iter().map(|f| f.0).collect()).unwrap_or_default();
    for f in ["vodka.exe", LAUNCHER, "LICENSE", "README.md", "CHANGELOG.md"] {
        set.insert(f.into());
    }
    for e in fs::read_dir(root.join("shader-replace")).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if shader_name(&name) {
            set.insert(format!("shader-replace/{name}"));
        }
    }
    if root.join("shader-replace").join("nvidia-od").join(SHADOW_OD).is_file() {
        set.insert(format!("shader-replace/nvidia-od/{SHADOW_OD}"));
    }
    set.into_iter().filter(|f| rel_path(root, f).is_file()).collect()
}

/// Checks `zip` against `want` (SHA-256), unpacks it into a staging folder in `root` and puts it
/// in place. `from` names the version it replaces; `pair` is the version a rollback must carry.
/// Returns what was done, also written to the backup folder for a later undo.
fn install_zip(root: &Path, zip: &Path, want: &str, to: &str, from: &str, pair: Option<[u64; 3]>, progress: &dyn Fn(u64, u64, &str), fault: &dyn Fn(usize) -> Res<()>) -> Res<Undo> {
    progress(0, 0, "comprobando SHA-256");
    if !sha256_file(zip)?.eq_ignore_ascii_case(want) {
        return Err("el zip no coincide con el SHA-256 de SHA256SUMS.txt: descarga descartada, no se ha cambiado nada".into());
    }
    let staging = root.join(format!("{STAGING_PREFIX}{}", to.replace(|c: char| !c.is_ascii_alphanumeric() && c != '.', "-")));
    if staging.exists() {
        fs::remove_dir_all(&staging).map_err(err("limpiar una actualización anterior a medias"))?;
    }
    fs::create_dir_all(&staging).map_err(err("crear la carpeta de la actualización"))?;
    let result = (|| -> Res<Undo> {
        progress(0, 0, "descomprimiendo");
        let staged = unpack(zip, &staging.join("nuevo"), pair)?;
        progress(0, 0, "cambiando archivos");
        let backup = new_backup(root, if from.is_empty() { "sin-version" } else { from });
        let steps = apply(root, &staged, &backup, fault)?;
        let folder = backup.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let undo = undo_of(&steps, from, to, &folder);
        if backup.is_dir() {
            let json = serde_json::to_vec_pretty(&undo).map_err(err("guardar la lista de cambios"))?;
            let _ = crate::util::write_atomic(&backup.join(UNDO_FILE), &json);
        }
        let _ = write_record(root, to, &staged.files);
        Ok(undo)
    })();
    let _ = fs::remove_dir_all(&staging);
    result
}

/// Installs release `tag` over the VODKA in `root` (`stored`: the version Ocaso recorded). Newer
/// or older; older ones only as VODKA allows (v0.4.15 and later, a matching pair).
pub fn move_to(root: &Path, stored: &str, tag: &str, progress: impl Fn(u64, u64, &str)) -> Res<(String, Undo)> {
    let target = stable(tag).ok_or("esa no es una versión estable de VODKA")?;
    if let Some(n) = crate::util::running_named(&["vodka.exe", LAUNCHER]) {
        return Err(format!("VODKA está abierto ({n}): ciérralo antes de cambiar de versión"));
    }
    crate::util::ensure_no_port_running("cambiar la versión de VODKA")?;
    if !root.join("vodka.exe").is_file() {
        return Err(format!("no encuentro vodka.exe en {}", root.display()));
    }
    let (now, _) = installed(root, stored);
    let current = stable(&now);
    if current == Some(target) {
        return Err(format!("ya tienes VODKA {tag}"));
    }
    let back = current.is_some_and(|c| target < c);
    if back && target < FIRST_PAIRED {
        return Err(format!("VODKA solo deja volver hasta la {}", tag_of(FIRST_PAIRED)));
    }
    let rel = releases()?.into_iter().find(|r| r.tag == tag).ok_or_else(|| format!("{tag} no está entre las versiones estables publicadas de VODKA"))?;
    let temp = std::env::temp_dir().join(format!("ocaso-vodka-{tag}-{}", crate::util::stamp()));
    let _ = fs::remove_dir_all(&temp);
    fs::create_dir_all(&temp).map_err(err("crear una carpeta temporal"))?;
    let result = (|| -> Res<Undo> {
        let (zip, want) = fetch_package(&rel, &temp, &progress)?;
        // Both programs of one build, and the launcher saying it is that release (history.rs:200-223).
        install_zip(root, &zip, &want, tag, &now, Some(target), &progress, &|_| Ok(()))
    })();
    let _ = fs::remove_dir_all(&temp);
    let undo = result?;
    prune_backups(root, KEEP_BACKUPS);
    progress(rel.size, rel.size, "listo");
    let line = if back {
        format!("VODKA ha vuelto a la {tag}. Tus partidas, ajustes y caché siguen igual; lo que cambió queda en {}.", undo.folder)
    } else {
        format!("VODKA actualizado a la {tag}. Tus partidas, ajustes y caché siguen igual; lo que cambió queda en {}.", undo.folder)
    };
    Ok((line, undo))
}

/// A fresh install of the latest release into `folder` (which must not have one yet).
pub fn install_fresh(folder: &Path, progress: impl Fn(u64, u64, &str)) -> Res<String> {
    let rel = releases()?.into_iter().next().ok_or("VODKA no tiene ninguna versión estable publicada")?;
    fs::create_dir_all(folder).map_err(err("crear la carpeta"))?;
    let temp = std::env::temp_dir().join(format!("ocaso-vodka-{}-{}", rel.tag, crate::util::stamp()));
    let _ = fs::remove_dir_all(&temp);
    fs::create_dir_all(&temp).map_err(err("crear una carpeta temporal"))?;
    let result = (|| -> Res<()> {
        let (zip, want) = fetch_package(&rel, &temp, &progress)?;
        let u = install_zip(folder, &zip, &want, &rel.tag, "", stable(&rel.tag), &progress, &|_| Ok(()))?;
        // Nothing was replaced in an empty folder: no backup to keep.
        let _ = fs::remove_dir(folder.join(&u.folder));
        Ok(())
    })();
    let _ = fs::remove_dir_all(&temp);
    result?;
    progress(rel.size, rel.size, "listo");
    Ok(rel.tag)
}

// ---------- undo ----------

/// How many version backups stay in VODKA's folder (each one is about 40 MB).
const KEEP_BACKUPS: usize = 2;

/// Removes the oldest version backups beyond `keep`. Only folders Ocaso made (the prefix and a
/// readable undo record) are touched; anything else in VODKA's folder stays.
fn prune_backups(root: &Path, keep: usize) {
    let Ok(rd) = fs::read_dir(root) else { return };
    let mut all: Vec<(String, PathBuf)> = rd
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(BACKUP_PREFIX) && e.path().is_dir())
        .filter_map(|e| {
            let u = serde_json::from_slice::<Undo>(&fs::read(e.path().join(UNDO_FILE)).ok()?).ok()?;
            Some((u.when, e.path()))
        })
        .collect();
    all.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, dir) in all.into_iter().skip(keep) {
        let _ = fs::remove_dir_all(dir);
    }
}

/// The newest move recorded in a backup folder, not undone yet.
pub fn last_undo(root: &Path) -> Option<Undo> {
    let mut all: Vec<Undo> = fs::read_dir(root)
        .ok()?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(BACKUP_PREFIX))
        .filter_map(|e| serde_json::from_slice::<Undo>(&fs::read(e.path().join(UNDO_FILE)).ok()?).ok())
        .collect();
    all.sort_by(|a, b| a.when.cmp(&b.when));
    all.pop()
}

/// Undoes the last move without downloading anything: the files it placed go to a new folder, and
/// what it replaced or retired comes back. That folder records the reverse, so it can be undone too.
pub fn undo_last(root: &Path, stored: &str) -> Res<String> {
    if let Some(n) = crate::util::running_named(&["vodka.exe", LAUNCHER]) {
        return Err(format!("VODKA está abierto ({n}): ciérralo antes de cambiar de versión"));
    }
    crate::util::ensure_no_port_running("cambiar la versión de VODKA")?;
    let u = last_undo(root).ok_or("no hay ningún cambio de versión de VODKA que deshacer")?;
    let (now, _) = installed(root, stored);
    if !now.is_empty() && now != u.to {
        return Err(format!("la última actualización llevó a la {}, pero ahora tienes la {now}: no la deshago", u.to));
    }
    let backup = root.join(&u.folder);
    for rel in u.had.iter().chain(&u.retired) {
        if !rel_path(&backup, rel).is_file() {
            return Err(format!("falta {rel} en {}: no se puede deshacer", u.folder));
        }
    }
    let aside = new_backup(root, &u.to);
    let mut steps: Vec<(PathBuf, PathBuf)> = vec![];
    let result = (|| -> Res<()> {
        for rel in &u.placed {
            let here = rel_path(root, rel);
            if here.is_file() {
                let to = rel_path(&aside, rel);
                move_file(&here, &to)?;
                steps.push((to, here));
            }
        }
        for rel in u.had.iter().chain(&u.retired) {
            let (from, here) = (rel_path(&backup, rel), rel_path(root, rel));
            move_file(&from, &here)?;
            steps.push((here, from));
        }
        Ok(())
    })();
    if let Err(e) = result {
        let failed: Vec<String> = steps.iter().rev().filter_map(|(now_at, was_at)| move_file(now_at, was_at).err()).collect();
        return Err(if failed.is_empty() {
            format!("no se pudo deshacer, queda como estaba: {e}")
        } else {
            format!("no se pudo deshacer ({e}) y no todo ha vuelto a su sitio: {}", failed.join("; "))
        });
    }
    // The reverse move, so this can be undone as well; the old list is kept as done.
    let back_in: BTreeSet<&String> = u.had.iter().chain(&u.retired).collect();
    let reverse = Undo {
        from: u.to.clone(),
        to: u.from.clone(),
        when: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        folder: aside.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        placed: back_in.iter().map(|s| s.to_string()).collect(),
        had: u.placed.iter().filter(|p| back_in.contains(p)).cloned().collect(),
        retired: u.placed.iter().filter(|p| !back_in.contains(p)).cloned().collect(),
    };
    if aside.is_dir() {
        if let Ok(json) = serde_json::to_vec_pretty(&reverse) {
            let _ = crate::util::write_atomic(&aside.join(UNDO_FILE), &json);
        }
    }
    let _ = fs::rename(backup.join(UNDO_FILE), backup.join(UNDONE_FILE));
    let files = package_files(root);
    let _ = write_record(root, &u.from, &files);
    Ok(if u.from.is_empty() {
        format!("Deshecho: VODKA vuelve a estar como antes de pasar a la {}. Tus partidas, ajustes y caché siguen igual.", u.to)
    } else {
        format!("Deshecho: VODKA vuelve a la {}. Tus partidas, ajustes y caché siguen igual.", u.from)
    })
}

// ---------- the check before playing ----------

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Finding {
    /// "block" (it will not start), "warn" (it starts, something will not work as set),
    /// "info" (worth knowing).
    pub level: &'static str,
    pub code: &'static str,
    /// Spanish, for the interface (English in src/i18n/en/vodka-update.ts).
    pub text: String,
}

fn finding(level: &'static str, code: &'static str, text: impl Into<String>) -> Finding {
    Finding { level, code, text: text.into() }
}

#[derive(Serialize, Debug)]
pub struct Preflight {
    /// The active port is VODKA (otherwise nothing is checked).
    pub vodka: bool,
    pub installed: String,
    pub known: &'static str,
    /// No "block" finding.
    pub ok: bool,
    pub findings: Vec<Finding>,
}

/// The CPU features an x86-64-v3 build needs that this processor lacks (VODKA cpu.rs:8-37).
fn missing_cpu_features() -> Vec<&'static str> {
    #[cfg(target_arch = "x86_64")]
    {
        let have: [(&str, bool); 15] = [
            ("AVX2", std::is_x86_feature_detected!("avx2")),
            ("AVX", std::is_x86_feature_detected!("avx")),
            ("BMI1", std::is_x86_feature_detected!("bmi1")),
            ("BMI2", std::is_x86_feature_detected!("bmi2")),
            ("F16C", std::is_x86_feature_detected!("f16c")),
            ("FMA", std::is_x86_feature_detected!("fma")),
            ("LZCNT", std::is_x86_feature_detected!("lzcnt")),
            ("MOVBE", std::is_x86_feature_detected!("movbe")),
            ("XSAVE", std::is_x86_feature_detected!("xsave")),
            ("SSE3", std::is_x86_feature_detected!("sse3")),
            ("SSSE3", std::is_x86_feature_detected!("ssse3")),
            ("SSE4.1", std::is_x86_feature_detected!("sse4.1")),
            ("SSE4.2", std::is_x86_feature_detected!("sse4.2")),
            ("POPCNT", std::is_x86_feature_detected!("popcnt")),
            ("CMPXCHG16B", std::is_x86_feature_detected!("cmpxchg16b")),
        ];
        have.into_iter().filter(|(_, ok)| !ok).map(|(n, _)| n).collect()
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        vec![]
    }
}

/// vodka.exe is an x86-64-v3 build: it carries `VODKA-CPU:x86-64-v3;` (VODKA cpu.rs:6, 45-80).
fn exe_needs_v3(exe: &Path) -> bool {
    const MARK: &[u8] = b"VODKA-CPU:x86-64-v3;";
    let Ok(mut f) = File::open(exe) else { return false };
    let mut buf = vec![0u8; 1 << 20];
    let mut carry: Vec<u8> = vec![];
    loop {
        let Ok(n) = f.read(&mut buf) else { return false };
        if n == 0 {
            return false;
        }
        let mut chunk = std::mem::take(&mut carry);
        chunk.extend_from_slice(&buf[..n]);
        if find(&chunk, MARK).is_some() {
            return true;
        }
        carry = chunk[chunk.len().saturating_sub(MARK.len() - 1)..].to_vec();
    }
}

/// What stops vodka.exe from starting, cheap enough to check at every "jugar": vodka.exe there
/// and not empty, shader-replace\ with files, and a CPU the build runs on.
pub fn blockers(root: &Path) -> Vec<Finding> {
    let mut out = vec![];
    let exe = root.join("vodka.exe");
    match fs::metadata(&exe) {
        Ok(m) if m.len() > 0 => {}
        _ => out.push(finding("block", "engine_missing", "Falta vodka.exe o está vacío: vuelve a instalar VODKA desde «ports».")),
    }
    let shaders = root.join("shader-replace");
    let any = fs::read_dir(&shaders).map(|mut d| d.any(|e| e.is_ok_and(|e| e.file_type().is_ok_and(|t| t.is_file())))).unwrap_or(false);
    if !any {
        out.push(finding("block", "shaders_missing", "La carpeta shader-replace de VODKA falta o está vacía: vuelve a instalar VODKA desde «ports»."));
    }
    let lacking = missing_cpu_features();
    if !lacking.is_empty() && exe_needs_v3(&exe) {
        out.push(finding("block", "cpu", format!("Este VODKA necesita un procesador x86-64-v3 y al tuyo le falta: {}.", lacking.join(", "))));
    }
    out
}

/// shader-replace\ against what Ocaso installed (when it did): files missing or of another size,
/// declarations without their .dxil, and another fork's pack mixed in (pcsetup/shaders.rs:48-120).
fn shader_findings(root: &Path) -> Vec<Finding> {
    let mut out = vec![];
    let dir = root.join("shader-replace");
    if let Some(rec) = read_record(root) {
        let bad: Vec<&str> = rec
            .files
            .iter()
            .filter(|(rel, size, _)| rel.starts_with("shader-replace/") && fs::metadata(rel_path(root, rel)).map(|m| m.len() != *size).unwrap_or(true))
            .map(|(rel, _, _)| rel.as_str())
            .collect();
        if !bad.is_empty() {
            out.push(finding(
                "warn",
                "shaders_changed",
                format!("Faltan o han cambiado {} archivos de shader-replace desde que Ocaso instaló VODKA {}: vuelve a instalar esa versión en «actualizar».", bad.len(), rec.version),
            ));
        }
    }
    let names: BTreeSet<String> = fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().to_ascii_lowercase()).collect();
    let orphans = names
        .iter()
        .filter(|n| shader_name(n) && !n.ends_with(".dxil"))
        .filter(|n| !names.contains(&format!("{}.dxil", n.rsplitn(2, '.').nth(1).unwrap_or(n))))
        .count();
    if orphans > 0 {
        out.push(finding("warn", "shaders_orphan", format!("En shader-replace hay {orphans} archivos sin su .dxil: la carpeta está incompleta. Vuelve a instalar VODKA en «actualizar».")));
    }
    if names.contains(".shader-pack-version") {
        out.push(finding("warn", "shaders_foreign", "En shader-replace hay shaders de otro port (.shader-pack-version de ReVIctory): con ellos el mundo puede verse negro."));
    }
    out
}

/// The check before playing VODKA. `stored`: the version Ocaso recorded for the port.
pub fn preflight(paths: &Paths, profile: Profile, stored: &str, card: &crate::runtimes::Card) -> Preflight {
    let root = &paths.root;
    let mut f = blockers(root);
    match paths.game_dir() {
        Ok(g) if g.join(crate::util::TITLE_EXE).is_file() => {}
        Ok(g) => f.push(finding("block", "game", format!("No encuentro el juego en {}: dile a Ocaso dónde está en «ports», «configurar».", g.display()))),
        Err(e) => f.push(finding("block", "game", e)),
    }
    let missing = crate::vodka::missing(root);
    if !missing.is_empty() {
        f.push(finding("block", "runtimes", format!("Faltan componentes que VODKA necesita para arrancar ({}): en «ports», pulsa «configurar» en VODKA.", missing.iter().map(|p| p.title).collect::<Vec<_>>().join(", "))));
    }
    // The components the current settings ask for (Frame Warp, Neural Rendering, XeSS...).
    for n in crate::vodka_settings::missing_for(paths, profile, card) {
        f.push(finding("warn", "runtime_needed", format!("{}: {} y no está instalado; sin él, eso no funcionará. Instálalo en «componentes».", n.title, n.why)));
    }
    // Combinations VODKA refuses or warns about (vodka_settings.rs).
    for i in crate::vodka_settings::issues_for(paths, profile, card) {
        let level = match i.level {
            "error" => "warn",
            "warn" if i.code.ends_with("experimental") || i.code == "nr_cost" => "info",
            "warn" => "warn",
            _ => "info",
        };
        f.push(Finding { level, code: i.code, text: i.text });
    }
    f.extend(shader_findings(root));
    // A laptop in a saving mode, a plan that holds the CPU back, a card with a low power limit
    // (power.rs; read only).
    for w in crate::power::limit_warnings() {
        f.push(finding("warn", w.code, w.text));
    }
    if programs_differ(root) {
        f.push(finding("warn", "build_mismatch", "vodka.exe y vodka-launcher.exe son de compilaciones distintas (no llevan la misma marca de compilación): VODKA puede no arrancar o comportarse raro. Vuelve a instalar tu versión en «actualizar»."));
    }
    let (inst, _) = installed(root, stored);
    let known = KNOWN.trim_start_matches('v');
    match stable(&inst) {
        None => f.push(finding("info", "version_unknown", format!("No sé qué versión de VODKA tienes: Ocaso está preparado para la {known}."))),
        Some(v) if v < stable(KNOWN).unwrap() => f.push(finding("info", "version_old", format!("Tienes VODKA {inst}; Ocaso está preparado para la {known}. Algunos ajustes no existen en tu versión: actualízalo en «actualizar»."))),
        Some(v) if v > stable(KNOWN).unwrap() => f.push(finding("info", "version_new", format!("Tienes VODKA {inst}, más nuevo que la {known} que conoce Ocaso: los ajustes nuevos aún no salen aquí."))),
        _ => {}
    }
    let ok = !f.iter().any(|x| x.level == "block");
    let rank = |l: &str| match l {
        "block" => 0,
        "warn" => 1,
        _ => 2,
    };
    f.sort_by_key(|x| rank(x.level));
    Preflight { vodka: true, installed: inst, known: KNOWN, ok, findings: f }
}

/// vodka.exe and vodka-launcher.exe of `root` carry different build stamps (VODKA 0.8.0 warns
/// about the same, CHANGELOG.md:20 at v0.8.1). False when either is missing or has no stamp (a
/// build older than 0.4.15). Read once per change of either file.
fn programs_differ(root: &Path) -> bool {
    use std::sync::Mutex;
    type Seen = (PathBuf, [(u64, Option<std::time::SystemTime>); 2], bool);
    static SEEN: Mutex<Option<Seen>> = Mutex::new(None);
    let files = [root.join("vodka.exe"), root.join(LAUNCHER)];
    let mut key = [(0u64, None); 2];
    for (k, f) in key.iter_mut().zip(&files) {
        let Ok(m) = fs::metadata(f) else { return false };
        *k = (m.len(), m.modified().ok());
    }
    if let Some((r, k, v)) = SEEN.lock().unwrap().as_ref() {
        if r == root && *k == key {
            return *v;
        }
    }
    let stamps: Vec<Option<Vec<u8>>> = files.iter().map(|f| fs::read(f).ok().and_then(|b| build_stamp(&b))).collect();
    let differ = matches!((&stamps[0], &stamps[1]), (Some(a), Some(b)) if a != b);
    *SEEN.lock().unwrap() = Some((root.to_path_buf(), key, differ));
    differ
}

/// The graphics card as runtimes.rs wants it, from Ocaso's hardware reading.
pub fn card_now() -> crate::runtimes::Card {
    // One detection for the whole app: NVIDIA via nvidia-smi, AMD and Intel from the registry.
    crate::hw_profiles::card()
}

// ---------- commands ----------

use crate::AppState;
use tauri::{Emitter, State};

fn vodka_port(state: &State<'_, AppState>, id: &str) -> Res<crate::ports::Port> {
    state.cfg.lock().unwrap().ports.iter().find(|p| p.id == id && p.kind == "vodka").cloned().ok_or_else(|| "ese VODKA ya no está en la lista".to_string())
}

fn store_version(state: &State<'_, AppState>, id: &str, tag: &str) -> Res<()> {
    let mut cfg = state.cfg.lock().unwrap();
    let mut next = cfg.clone();
    if let Some(q) = next.ports.iter_mut().find(|q| q.id == id) {
        q.version = tag.to_string();
        crate::ports::sync_name(q, tag);
    }
    crate::util::save_config(&state.app_dir, &next)?;
    *cfg = next;
    Ok(())
}

/// Installed and published versions of a VODKA port, the changes in between, the download size,
/// what it does to the shader cache, the versions it can go back to and the last undoable move.
#[tauri::command]
pub async fn vodka_versions(state: State<'_, AppState>, id: String) -> Res<Versions> {
    let p = vodka_port(&state, &id)?;
    crate::blocking(move || Ok(versions(Path::new(&p.root), &p.version))).await
}

/// Moves a VODKA port to release `tag` (newer or older), transactionally. Progress comes as
/// "vodka-update-progress" (done, total, stage).
#[tauri::command]
pub async fn vodka_install_version(app: tauri::AppHandle, state: State<'_, AppState>, id: String, tag: String) -> Res<String> {
    let p = vodka_port(&state, &id)?;
    let tag2 = tag.clone();
    let (line, undo) = crate::blocking(move || {
        move_to(Path::new(&p.root), &p.version, &tag2, move |done, total, stage| {
            let _ = app.emit("vodka-update-progress", (done, total, stage.to_string()));
        })
    })
    .await?;
    store_version(&state, &id, &undo.to)?;
    Ok(line)
}

/// Undoes the last version change of a VODKA port, from its backup folder.
#[tauri::command]
pub async fn vodka_undo(state: State<'_, AppState>, id: String) -> Res<String> {
    let p = vodka_port(&state, &id)?;
    let root = PathBuf::from(&p.root);
    let stored = p.version.clone();
    let (line, now) = crate::blocking(move || {
        let line = undo_last(&root, &stored)?;
        Ok((line, installed(&root, "").0))
    })
    .await?;
    store_version(&state, &id, &now)?;
    Ok(line)
}

/// The check before playing, for the active port and `profile` ("main" when not given). For a
/// port that is not VODKA, `vodka` is false and nothing is checked.
#[tauri::command]
pub async fn vodka_preflight(state: State<'_, AppState>, profile: Option<String>) -> Res<Preflight> {
    let cfg = state.cfg.lock().unwrap().clone();
    let prof = Profile::parse(profile.as_deref().unwrap_or("main"))?;
    crate::blocking(move || {
        let port = cfg.ports.iter().find(|p| p.id == cfg.active_port).cloned();
        let Some(port) = port.filter(|p| p.kind == "vodka") else {
            return Ok(Preflight { vodka: false, installed: String::new(), known: KNOWN, ok: true, findings: vec![] });
        };
        let paths = Paths::new(&port.root)?;
        Ok(preflight(&paths, prof, &port.version, &card_now()))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ocaso-vodka-up-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// A fake launcher exe: MZ, a build stamp and a VS_VERSION_INFO block for `v`.
    fn launcher_bytes(v: [u64; 3], stamp: &str) -> Vec<u8> {
        let mut b = b"MZ fake launcher ".to_vec();
        b.extend_from_slice(format!("VODKA-BUILD-ID:{stamp};").as_bytes());
        b.extend("VS_VERSION_INFO".encode_utf16().flat_map(|c| c.to_le_bytes()));
        b.extend([0u8; 4]);
        let ms = ((v[0] as u32) << 16) | v[1] as u32;
        let ls = (v[2] as u32) << 16;
        for w in [0xfeef04bdu32, 0x10000, ms, ls, ms, ls] {
            b.extend(w.to_le_bytes());
        }
        b.extend(b" launcher-config.json tail");
        b
    }

    fn core_bytes(stamp: &str) -> Vec<u8> {
        format!("MZ fake vodka VODKA-BUILD-ID:{stamp}; VODKA-CPU:x86-64-v2;").into_bytes()
    }

    /// A vodka-win64.zip with the given shader files and both programs.
    fn make_zip(dir: &Path, v: [u64; 3], shaders: &[(&str, &[u8])], extra: &[(&str, &[u8])]) -> (PathBuf, String) {
        let stamp = format!("abcdef12345{}-2026121500000{}", v[2], v[2]);
        let path = dir.join(format!("vodka-{}.zip", tag_of(v)));
        let mut w = zip::ZipWriter::new(File::create(&path).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        w.start_file("vodka.exe", o).unwrap();
        w.write_all(&core_bytes(&stamp)).unwrap();
        w.start_file(LAUNCHER, o).unwrap();
        w.write_all(&launcher_bytes(v, &stamp)).unwrap();
        w.start_file("README.md", o).unwrap();
        w.write_all(format!("VODKA {}", tag_of(v)).as_bytes()).unwrap();
        for (n, b) in shaders {
            w.start_file(format!("shader-replace/{n}"), o).unwrap();
            w.write_all(b).unwrap();
        }
        for (n, b) in extra {
            w.start_file(*n, o).unwrap();
            w.write_all(b).unwrap();
        }
        w.finish().unwrap();
        let sha = sha256_file(&path).unwrap();
        (path, sha)
    }

    const A: &str = "0123456789abcdef";
    const B: &str = "fedcba9876543210";
    const C: &str = "1111222233334444";

    /// A VODKA folder as a player has it: an older version, saves, settings, bindings, a mod, the
    /// shader cache, runtimes and a foreign file in shader-replace.
    fn installed_root(dir: &Path) -> PathBuf {
        let root = dir.join("VODKA");
        let w = |rel: &str, b: &[u8]| {
            let p = rel_path(&root, rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, b).unwrap();
        };
        let stamp = "abcdef123454-20261215000004";
        w("vodka.exe", &core_bytes(stamp));
        w(LAUNCHER, &launcher_bytes([0, 7, 4], stamp));
        w("README.md", b"VODKA v0.7.4");
        w(&format!("shader-replace/{A}.compute.dxil"), b"old a dxil");
        w(&format!("shader-replace/{A}.compute.cbvs"), b"old a cbvs");
        w(&format!("shader-replace/{C}.pixel.dxil"), b"old c dxil");
        w(&format!("shader-replace/{C}.pixel.srvs"), b"old c srvs");
        w("shader-replace/my-notes.txt", b"not VODKA's");
        w("data/7952987A/settings.ini", b"frame_warp = off\n");
        w("data/7952987A/SARC0001", b"a save");
        w("bindings.ini", b"[keys]\n");
        w("launcher-config.json", b"{}");
        w("mods/mine.asi", b"mod");
        w("cache/shaders/abc.vsh5", b"cache");
        w("dlss/nvngx_dlss.dll", b"dlss");
        w("enhanced/vodka-launch.ini", b"rainFix = off\n");
        root
    }

    fn player_files_intact(root: &Path) {
        for (rel, b) in [
            ("data/7952987A/settings.ini", &b"frame_warp = off\n"[..]),
            ("data/7952987A/SARC0001", b"a save"),
            ("bindings.ini", b"[keys]\n"),
            ("launcher-config.json", b"{}"),
            ("mods/mine.asi", b"mod"),
            ("cache/shaders/abc.vsh5", b"cache"),
            ("dlss/nvngx_dlss.dll", b"dlss"),
            ("enhanced/vodka-launch.ini", b"rainFix = off\n"),
            ("shader-replace/my-notes.txt", b"not VODKA's"),
        ] {
            assert_eq!(fs::read(rel_path(root, rel)).unwrap(), b, "{rel} must stay as it was");
        }
    }

    fn new_shaders() -> Vec<(String, Vec<u8>)> {
        vec![
            (format!("{A}.compute.dxil"), b"new a dxil".to_vec()),
            (format!("{A}.compute.cbvs"), b"new a cbvs".to_vec()),
            (format!("{B}.vertex.dxil"), b"new b dxil".to_vec()),
            (format!("{B}.vertex.tuavs"), b"new b tuavs".to_vec()),
        ]
    }

    fn zip_075(dir: &Path) -> (PathBuf, String) {
        let s = new_shaders();
        let refs: Vec<(&str, &[u8])> = s.iter().map(|(n, b)| (n.as_str(), b.as_slice())).collect();
        make_zip(dir, [0, 7, 5], &refs, &[("data/7952987A/settings.ini", b"from the zip"), ("dlss/nvngx_dlss.dll", b"zip dlss")])
    }

    fn none(_: u64, _: u64, _: &str) {}

    #[test]
    fn only_the_newest_backups_stay() {
        let root = std::env::temp_dir().join(format!("ocaso-prune-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for (name, when) in [("v0.7.2", "2026-12-14 10:00:00"), ("v0.7.3", "2026-12-14 18:00:00"), ("v0.7.4", "2026-12-15 06:00:00")] {
            let d = root.join(format!("{BACKUP_PREFIX}{name}"));
            fs::create_dir_all(&d).unwrap();
            let u = Undo { from: name.into(), to: "v0.7.5".into(), when: when.into(), folder: format!("{BACKUP_PREFIX}{name}"), ..Default::default() };
            fs::write(d.join(UNDO_FILE), serde_json::to_vec(&u).unwrap()).unwrap();
        }
        // A folder with the prefix but no record of Ocaso's is not Ocaso's to delete.
        fs::create_dir_all(root.join(format!("{BACKUP_PREFIX}mio"))).unwrap();
        prune_backups(&root, 2);
        let left = |n: &str| root.join(format!("{BACKUP_PREFIX}{n}")).is_dir();
        assert!(!left("v0.7.2") && left("v0.7.3") && left("v0.7.4") && left("mio"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn update_succeeds_and_keeps_the_players_things() {
        let dir = tmp("ok");
        let root = installed_root(&dir);
        let (zip, sha) = zip_075(&dir);
        let u = install_zip(&root, &zip, &sha, "v0.7.5", "v0.7.4", None, &none, &|_| Ok(())).unwrap();
        assert_eq!(installed_version(&root).as_deref(), Some("v0.7.5"));
        assert_eq!(fs::read(root.join("shader-replace").join(format!("{A}.compute.cbvs"))).unwrap(), b"new a cbvs");
        assert_eq!(fs::read(root.join("shader-replace").join(format!("{B}.vertex.tuavs"))).unwrap(), b"new b tuavs");
        // The old version's shaders the new one does not bring are gone from shader-replace...
        assert!(!root.join("shader-replace").join(format!("{C}.pixel.srvs")).exists());
        assert!(!root.join("shader-replace").join(format!("{C}.pixel.dxil")).exists());
        // ...but kept in the backup folder, with everything replaced.
        let back = root.join(&u.folder);
        assert_eq!(u.folder, "version-anterior-v0.7.4");
        assert_eq!(fs::read(back.join("shader-replace").join(format!("{C}.pixel.srvs"))).unwrap(), b"old c srvs");
        assert_eq!(fs::read(back.join("vodka.exe")).unwrap(), core_bytes("abcdef123454-20261215000004"));
        assert!(u.retired.contains(&format!("shader-replace/{C}.pixel.srvs")));
        // Files the zip brought outside the allowed list never land (data, runtimes).
        player_files_intact(&root);
        assert!(back.join(UNDO_FILE).is_file());
        assert_eq!(read_record(&root).unwrap().version, "v0.7.5");
        assert!(!root.join(".ocaso-nueva-v0.7.5").exists(), "the staging folder goes away");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_corrupt_download_changes_nothing() {
        let dir = tmp("corrupt");
        let root = installed_root(&dir);
        let (zip, sha) = zip_075(&dir);
        let mut bytes = fs::read(&zip).unwrap();
        let mid = bytes.len() / 2;
        bytes[mid] ^= 0xff;
        fs::write(&zip, &bytes).unwrap();
        let e = install_zip(&root, &zip, &sha, "v0.7.5", "v0.7.4", None, &none, &|_| Ok(())).unwrap_err();
        assert!(e.contains("SHA-256"), "{e}");
        assert_eq!(installed_version(&root).as_deref(), Some("v0.7.4"));
        assert_eq!(fs::read(root.join("shader-replace").join(format!("{C}.pixel.srvs"))).unwrap(), b"old c srvs");
        assert!(!fs::read_dir(&root).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with(BACKUP_PREFIX)));
        player_files_intact(&root);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failure_halfway_puts_everything_back() {
        // 0: before vodka.exe; 2 and 5: among the files; 7 and 8: while retiring old shaders.
        for at in [0usize, 2, 5, 7, 8] {
            let dir = tmp(&format!("half{at}"));
            let root = installed_root(&dir);
            let before: Vec<(String, Vec<u8>)> = walk(&root);
            let (zip, sha) = zip_075(&dir);
            let calls = Cell::new(0);
            let e = install_zip(&root, &zip, &sha, "v0.7.5", "v0.7.4", None, &none, &|i| {
                calls.set(calls.get() + 1);
                if i == at { Err("disco lleno (prueba)".into()) } else { Ok(()) }
            })
            .unwrap_err();
            assert!(e.contains("queda como estaba"), "{e}");
            assert!(calls.get() > at);
            let after: Vec<(String, Vec<u8>)> = walk(&root).into_iter().filter(|(p, _)| !p.starts_with(BACKUP_PREFIX)).collect();
            assert_eq!(before, after, "step {at}: every file back as it was");
            assert_eq!(installed_version(&root).as_deref(), Some("v0.7.4"));
            let _ = fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn a_bad_package_is_refused_before_touching_anything() {
        let dir = tmp("bad");
        let root = installed_root(&dir);
        // A sidecar without its .dxil.
        let (zip, sha) = make_zip(&dir, [0, 7, 5], &[(&format!("{B}.vertex.tuavs"), b"x"), (&format!("{A}.compute.dxil"), b"y")], &[]);
        let e = install_zip(&root, &zip, &sha, "v0.7.5", "v0.7.4", None, &none, &|_| Ok(())).unwrap_err();
        assert!(e.contains("sin su .dxil"), "{e}");
        // A shader file VODKA would not ship.
        let (zip, sha) = make_zip(&dir, [0, 7, 5], &[(&format!("{A}.compute.dxil"), b"y"), ("evil.exe", b"z")], &[]);
        let e = install_zip(&root, &zip, &sha, "v0.7.5", "v0.7.4", None, &none, &|_| Ok(())).unwrap_err();
        assert!(e.contains("no admite"), "{e}");
        assert_eq!(installed_version(&root).as_deref(), Some("v0.7.4"));
        player_files_intact(&root);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn retired_sidecars_come_back_with_undo_and_undo_can_be_undone() {
        let dir = tmp("undo");
        let root = installed_root(&dir);
        let before = walk(&root);
        let (zip, sha) = zip_075(&dir);
        install_zip(&root, &zip, &sha, "v0.7.5", "v0.7.4", None, &none, &|_| Ok(())).unwrap();
        let after_update = walk(&root);
        let u = last_undo(&root).unwrap();
        assert_eq!((u.from.as_str(), u.to.as_str()), ("v0.7.4", "v0.7.5"));
        let line = undo_last(&root, "v0.7.5").unwrap();
        assert!(line.contains("v0.7.4"), "{line}");
        let now: Vec<_> = walk(&root).into_iter().filter(|(p, _)| !p.starts_with(BACKUP_PREFIX) && p != RECORD_FILE).collect();
        let was: Vec<_> = before.into_iter().filter(|(p, _)| p != RECORD_FILE).collect();
        assert_eq!(now, was, "undo restores the old version, retired sidecars included");
        assert_eq!(fs::read(root.join("shader-replace").join(format!("{C}.pixel.srvs"))).unwrap(), b"old c srvs");
        player_files_intact(&root);
        // The undo of the undo brings 0.7.5 back.
        let again = last_undo(&root).unwrap();
        assert_eq!((again.from.as_str(), again.to.as_str()), ("v0.7.5", "v0.7.4"));
        undo_last(&root, "v0.7.4").unwrap();
        let redo: Vec<_> = walk(&root).into_iter().filter(|(p, _)| !p.starts_with(BACKUP_PREFIX) && p != RECORD_FILE).collect();
        let upd: Vec<_> = after_update.into_iter().filter(|(p, _)| !p.starts_with(BACKUP_PREFIX) && p != RECORD_FILE).collect();
        assert_eq!(redo, upd);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn going_back_needs_a_matching_pair() {
        let dir = tmp("pair");
        let root = installed_root(&dir);
        let s = new_shaders();
        let refs: Vec<(&str, &[u8])> = s.iter().map(|(n, b)| (n.as_str(), b.as_slice())).collect();
        let (zip, sha) = make_zip(&dir, [0, 7, 3], &refs, &[]);
        // The launcher says 0.7.3: asking for 0.7.2 is refused.
        let e = install_zip(&root, &zip, &sha, "v0.7.2", "v0.7.4", Some([0, 7, 2]), &none, &|_| Ok(())).unwrap_err();
        assert!(e.contains("no dice ser la v0.7.2"), "{e}");
        install_zip(&root, &zip, &sha, "v0.7.3", "v0.7.4", Some([0, 7, 3]), &none, &|_| Ok(())).unwrap();
        assert_eq!(installed_version(&root).as_deref(), Some("v0.7.3"));
        player_files_intact(&root);
        let _ = fs::remove_dir_all(&dir);
    }

    fn walk(root: &Path) -> Vec<(String, Vec<u8>)> {
        fn go(base: &Path, d: &Path, out: &mut Vec<(String, Vec<u8>)>) {
            for e in fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    go(base, &p, out);
                } else {
                    out.push((p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"), fs::read(&p).unwrap()));
                }
            }
        }
        let mut out = vec![];
        go(root, root, &mut out);
        out.sort();
        out
    }

    #[test]
    fn versions_and_names_follow_vodka() {
        assert_eq!(stable("v0.7.5"), Some([0, 7, 5]));
        for bad in ["0.7.5", "v0.7", "v0.7.5-rc1", "v0.07.5", "v0.7.5.1"] {
            assert_eq!(stable(bad), None, "{bad}");
        }
        assert!(shader_name(&format!("{A}.compute.tsrvs")) && shader_name(&format!("{A}.mesh.dxil")));
        assert!(!shader_name(&format!("{}.compute.dxil", A.to_uppercase())) && !shader_name(&format!("{A}.compute.exe")) && !shader_name("x.compute.dxil"));
        assert_eq!(allowed_entry("./shader-replace\\nvidia-od/191ecaed66eea3b1.compute.dxil").as_deref(), Some("shader-replace/nvidia-od/191ecaed66eea3b1.compute.dxil"));
        for bad in ["data/x", "../vodka.exe", "cache/a", "dlss/nvngx_dlss.dll", "launcher-config.json", "shader-replace/../vodka.exe", "c:/vodka.exe"] {
            assert_eq!(allowed_entry(bad), None, "{bad}");
        }
        let sums = format!("# hashes\n{}  vodka-win64.zip\n{} *other.zip\n", "a".repeat(64), "b".repeat(64));
        assert_eq!(checksum_for(&sums, ZIP), Some("a".repeat(64)));
        assert_eq!(checksum_for("short  vodka-win64.zip", ZIP), None);
        assert_eq!(launcher_version(&launcher_bytes([0, 7, 5], "x")), Some([0, 7, 5]));
        assert_eq!(build_stamp(&core_bytes("abcdef123456-20261215065735")).as_deref(), Some(&b"abcdef123456-20261215065735;"[..]));
        assert_eq!(build_stamp(b"MZ VODKA-BUILD-ID:nothex-123;"), None);
    }

    #[test]
    fn cache_impact_is_read_from_the_notes() {
        let n075 = "**Upgrading from v0.7.2, v0.7.3, or v0.7.4?** Keep your existing shader cache. v0.7.5 preserves **100% of existing CPU VSH5 shader translations and cached PSO blobs** with **zero full shader rebuild**.";
        let n072 = "- Store promoted bindings in the VSH5 shader cache. Upgrading from 0.7.1 rebuilds CPU shader translations once. Keep your existing cache.";
        assert_eq!(cache_from_notes("v0.7.5", n075).kind, "keeps");
        assert_eq!(cache_from_notes("v0.7.2", n072).kind, "once");
        assert_eq!(cache_from_notes("v0.9.0", "Bug fixes.").kind, "unknown");
        let rel = |tag: &str, notes: &str| Release {
            tag: tag.into(),
            title: tag.into(),
            published: String::new(),
            url: String::new(),
            notes: notes.into(),
            size: 1,
            cache: cache_from_notes(tag, notes),
            zip: crate::update::Asset { name: ZIP.into(), browser_download_url: String::new(), size: 1, digest: None },
            sums: crate::update::Asset { name: SUMS.into(), browser_download_url: String::new(), size: 1, digest: None },
            from: String::new(),
            source: VODKA_SOURCES[0],
        };
        assert_eq!(cache_through(&[rel("v0.7.5", n075), rel("v0.7.4", n075)]).kind, "keeps");
        assert_eq!(cache_through(&[rel("v0.7.5", n075), rel("v0.7.2", n072)]).tag, "v0.7.2");
        assert_eq!(cache_through(&[rel("v0.7.5", n075), rel("v0.7.3", "nothing")]).kind, "unknown");
        // 0.7.6 to 0.8.1, as their notes put it (GitHub bodies and CHANGELOG.md at v0.8.1).
        let n081 = "**Upgrade from v0.8.0.** Keep your shader cache. Zero shader or runtime changes: all 25,904 verified programs and existing driver pipelines stay 100% warm.";
        let n080 = "**Upgrade from v0.7.7.** Keep your shader cache. Compatible cached translations and driver pipelines stay reusable. Allow a brief first-launch pass to prepare the changed shaders.";
        let n077 = "> **Shader & pipeline cache notice:** Upgrading from `v0.7.6` triggers a **one-time shader translation and pipeline rebuild** (`VSH5` per-profile output-digest keys).";
        let n077b = "**Upgrade from v0.7.6.** Keep the cache and allow one shader translation pass, pipeline preparation and a startup manifest refresh.";
        let n076 = "**Upgrading from v0.7.2, v0.7.3, v0.7.4, or v0.7.5?** Keep your existing shader cache. v0.7.6 preserves 100% with **zero full shader rebuild**.";
        assert_eq!(cache_from_notes("v0.8.1", n081).kind, "keeps");
        assert_eq!(cache_from_notes("v0.8.0", n080).kind, "partial");
        assert_eq!(cache_from_notes("v0.7.7", n077).kind, "once");
        assert_eq!(cache_from_notes("v0.7.7", n077b).kind, "once");
        assert_eq!(cache_from_notes("v0.7.6", n076).kind, "keeps");
        // From 0.7.5 to 0.8.1 the move goes through 0.7.7: translated once, whatever the last says.
        let jump = [rel("v0.8.1", n081), rel("v0.8.0", n080), rel("v0.7.7", n077), rel("v0.7.6", n076)];
        assert_eq!((cache_through(&jump).kind, cache_through(&jump).tag.as_str()), ("once", "v0.7.7"));
        // From 0.7.7: the partial pass of 0.8.0.
        assert_eq!(cache_through(&jump[..2]).kind, "partial");
        assert_eq!(cache_through(&jump[..1]).kind, "keeps");
        assert_eq!(KNOWN, "v0.8.1");
    }

    #[test]
    fn programs_of_two_builds_are_told_apart() {
        let dir = tmp("stamps");
        fs::write(dir.join("vodka.exe"), core_bytes("abcdef123456-20261215065735")).unwrap();
        fs::write(dir.join(LAUNCHER), core_bytes("abcdef123456-20261215065735")).unwrap();
        assert!(!programs_differ(&dir));
        fs::write(dir.join(LAUNCHER), core_bytes("0123456789ab-20261216000000")).unwrap();
        assert!(programs_differ(&dir));
        // No stamp (an old build) is not a mismatch.
        fs::write(dir.join(LAUNCHER), b"MZ nothing here").unwrap();
        assert!(!programs_differ(&dir));
        let _ = fs::remove_dir_all(&dir);
    }

    /// VODKA's mirror on git.gtahub.st (Gitea JSON, trimmed): its releases are accepted only with
    /// its own pages and files, and a GitHub release is not one of its releases.
    #[test]
    fn the_mirror_lists_like_github() {
        let mirror = VODKA_SOURCES[1];
        let base = "https://git.gtahub.st/skuza/vodka/releases";
        let a = |tag: &str, n: &str, size: u64| format!(r#"{{"id":1,"name":"{n}","size":{size},"download_count":0,"uuid":"x","browser_download_url":"{base}/download/{tag}/{n}","type":"attachment"}}"#);
        let rel = |tag: &str| format!(
            r#"{{"id":9,"tag_name":"{tag}","name":"VODKA {tag}","body":"**Upgrade from v0.8.0.** Keep your shader cache.","html_url":"{base}/tag/{tag}","draft":false,"prerelease":false,"published_at":"2026-12-19T05:31:03Z","author":{{"login":"skuza"}},"assets":[{},{},{}]}}"#,
            a(tag, SUMS, 259), a(tag, "VODKA-Setup.exe", 18804322), a(tag, ZIP, 24866132)
        );
        let json = format!("[{},{}]", rel("v0.8.1"), rel("v0.8.0"));
        let list = parse_releases(&json, &mirror).unwrap();
        assert_eq!(list.iter().map(|r| r.tag.as_str()).collect::<Vec<_>>(), ["v0.8.1", "v0.8.0"]);
        assert_eq!(list[0].size, 24866132);
        assert_eq!(list[0].from, "git.gtahub.st");
        assert!(list[0].zip.digest.is_none());
        assert!(mirror.owns_download(&list[0].zip.browser_download_url));
        assert!(parse_releases(&json, &VODKA_SOURCES[0]).unwrap().is_empty(), "files of another forge are not GitHub's releases");
        assert_eq!(checksum_for("e12bd35aa927ef22825e6ae130b85f83de66baf06bf6e869c755f0d3662de040  vodka-win64.zip\n", ZIP).unwrap(), "e12bd35aa927ef22825e6ae130b85f83de66baf06bf6e869c755f0d3662de040");
    }

    #[test]
    fn releases_are_filtered_like_vodka_does() {
        let asset = |tag: &str, name: &str, size: u64| format!(r#"{{"name":"{name}","browser_download_url":"https://github.com/skuza-oss/vodka/releases/download/{tag}/{name}","size":{size}}}"#);
        let rel = |tag: &str, extra: &str, assets: String| {
            format!(r#"{{"tag_name":"{tag}","name":"VODKA {tag}","body":"notes","published_at":"2026-12-15T06:57:35Z","html_url":"https://github.com/skuza-oss/vodka/releases/tag/{tag}"{extra},"assets":[{assets}]}}"#)
        };
        let ok = |tag: &str| format!("{},{}", asset(tag, ZIP, 17181336), asset(tag, SUMS, 90));
        let json = format!(
            "[{},{},{},{},{},{}]",
            rel("v0.7.5", "", ok("v0.7.5")),
            rel("v0.7.6", r#","prerelease":true"#, ok("v0.7.6")),
            rel("v0.7.4", "", asset("v0.7.4", ZIP, 1)),
            rel("v0.7.3", "", format!("{},{}", asset("v0.7.3", ZIP, 300 * 1024 * 1024), asset("v0.7.3", SUMS, 90))),
            rel("v0.4.14", "", ok("v0.4.14")),
            rel("v0.7.2-beta", "", ok("v0.7.2-beta")),
        );
        let list = parse_releases(&json, &VODKA_SOURCES[0]).unwrap();
        let tags: Vec<_> = list.iter().map(|r| r.tag.as_str()).collect();
        assert_eq!(tags, ["v0.7.5", "v0.4.14"], "no pre-release, no release without SHA256SUMS.txt, no oversized zip");
        let mut v = Versions { installed: "v0.7.4".into(), from_exe: true, known: KNOWN, latest: None, newer: false, between: vec![], cache: cache_from_notes("", ""), size: 0, older: vec![], undo: None, error: String::new(), note: String::new() };
        fill(&mut v, list);
        assert!(v.newer);
        assert_eq!(v.size, 17181336);
        assert_eq!(v.between.len(), 1);
        assert!(v.older.is_empty(), "v0.4.14 predates paired builds");
    }

    #[test]
    fn blockers_and_shader_checks() {
        let dir = tmp("pre");
        let root = installed_root(&dir);
        assert!(blockers(&root).is_empty());
        fs::write(root.join("shader-replace").join(format!("{B}.vertex.tuavs")), b"orphan").unwrap();
        fs::write(root.join("shader-replace").join(".shader-pack-version"), b"victory").unwrap();
        let codes: Vec<_> = shader_findings(&root).into_iter().map(|f| f.code).collect();
        assert_eq!(codes, ["shaders_orphan", "shaders_foreign"]);
        fs::write(root.join("vodka.exe"), b"").unwrap();
        for e in fs::read_dir(root.join("shader-replace")).unwrap().flatten() {
            fs::remove_file(e.path()).unwrap();
        }
        let codes: Vec<_> = blockers(&root).into_iter().map(|f| f.code).collect();
        assert_eq!(codes, ["engine_missing", "shaders_missing"]);
        let _ = fs::remove_dir_all(&dir);
    }

    /// The real mirror: its newest release reads, and it is the same as GitHub's when both answer.
    #[test]
    #[ignore = "reads git.gtahub.st/skuza/vodka and github.com/skuza-oss/vodka"]
    fn real_mirror() {
        let mirror = releases_on(&VODKA_SOURCES[1]).unwrap();
        let first = &mirror[0];
        println!("espejo: {} {} bytes", first.tag, first.size);
        if let Ok(gh) = releases_on(&VODKA_SOURCES[0]) {
            let same = gh.iter().find(|r| r.tag == first.tag).expect("the mirror's newest is on GitHub");
            assert_eq!(same.size, first.size);
        }
    }

    /// The real releases on GitHub: the list reads, 0.7.5 is there with its size and cache note.
    #[test]
    #[ignore = "reads github.com/skuza-oss/vodka"]
    fn real_releases() {
        let list = releases().unwrap();
        let r = list.iter().find(|r| r.tag == "v0.7.5").expect("v0.7.5 is published");
        println!("{} {} bytes, caché: {:?}", r.tag, r.size, r.cache);
        assert!(r.size > 1_000_000);
        let v = { let mut v = Versions { installed: "v0.7.4".into(), from_exe: false, known: KNOWN, latest: None, newer: false, between: vec![], cache: cache_from_notes("", ""), size: 0, older: vec![], undo: None, error: String::new(), note: String::new() }; fill(&mut v, list); v };
        println!("between: {:?}", v.between.iter().map(|r| &r.tag).collect::<Vec<_>>());
    }

    /// The real 0.7.5 into a test folder, then back to 0.7.4 and undone: downloads about 40 MB twice.
    #[test]
    #[ignore = "downloads VODKA from GitHub"]
    fn real_install_update_and_back() {
        let dir = tmp("real");
        let root = dir.join("VODKA");
        let tag = install_fresh(&root, |_, _, _| ()).unwrap();
        assert_eq!(installed_version(&root), Some(tag.clone()));
        assert!(blockers(&root).iter().all(|b| b.code == "cpu"));
        let (line, _) = move_to(&root, &tag, "v0.7.4", |_, _, _| ()).unwrap();
        println!("{line}");
        assert_eq!(installed_version(&root).as_deref(), Some("v0.7.4"));
        println!("{}", undo_last(&root, "v0.7.4").unwrap());
        assert_eq!(installed_version(&root), Some(tag));
        let _ = fs::remove_dir_all(&dir);
    }
}
