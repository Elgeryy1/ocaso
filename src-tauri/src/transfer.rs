//! Bringing a story save from wherever it is to wherever the player wants to play it.
//!
//! Every PC port runs the Xbox Series build, so a save is the same bytes everywhere: the game's own
//! "Save Game Data" (an ASAV container) and its 296-byte "Save Game Header". Only the wrapping on
//! disk differs. Ocaso never decrypts or edits a save: it reads the two blobs from any of the
//! layouts below, checks that they belong together, and writes them into the target's layout.
//!
//! Sources (detected by content, as GTA6SaveTransfer worked out and tested on real saves):
//! - the XGameSave layout every port uses: `<name>~<fnv1a64>\v<N>\{manifest, 0, 1}`, in a folder or
//!   a zip (LarpCity, Darner, ReVIctory, VIctory's F1 > EXPORT SAVE zip, Mandy, Ocaso's backups);
//! - Windows Gaming Services (`containers.index`), as cloud-save downloaders write it;
//! - a folder holding "Save Game Data" and "Save Game Header" files;
//! - loose blobs paired by content (the header states the data's exact size and time).
//!
//! Getting the save off a console is done by other people's tools, never by Ocaso itself:
//! Xbox: Save Garage (github.com/NotHGM/save-garage) downloads the cloud save with the Xbox app's
//! own sign-in; PS5: gta6-ps5-to-victory (github.com/Noamb15/gta6-ps5-to-victory, MIT) turns a
//! decrypted PS5 save into a VIctory import zip, which Ocaso then reads like any other source.
//!
//! Writing: the target's saves and storage are zipped first; each container is written as a new
//! version beside the old one, read back and compared; only when every one matches are the old
//! versions removed. Anything that fails removes what this run wrote.

use crate::util::{err, Res, TITLE_ID};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const USER: &str = "0009000000000001";
pub const SCID: &str = "00000000-0000-0000-0000-00007952987a";
const DATA: &str = "Save Game Data";
const HEADER: &str = "Save Game Header";
const HEADER_LEN: usize = 296;
const MAX_BLOB: u64 = 64 * 1024 * 1024;
const MAX_ZIP: u64 = 1024 * 1024 * 1024;

// ---------- the format ----------

pub fn fnv1a64(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

pub fn container_folder(name: &str) -> String {
    format!("{name}~{:016x}", fnv1a64(name))
}

fn parse_manifest(b: &[u8]) -> Option<(String, String, Vec<String>)> {
    let mut parts = vec![];
    let mut i = 0;
    while i < b.len() {
        if b.len() - i < 4 || parts.len() > 1024 {
            return None;
        }
        let len = u32::from_le_bytes(b[i..i + 4].try_into().ok()?) as usize;
        i += 4;
        if len > 4096 || len > b.len() - i {
            return None;
        }
        parts.push(String::from_utf8_lossy(&b[i..i + len]).into_owned());
        i += len;
    }
    if parts.len() < 2 {
        return None;
    }
    let blobs = parts.split_off(2);
    Some((parts[0].clone(), parts[1].clone(), blobs))
}

fn build_manifest(name: &str, display: &str, blobs: &[String]) -> Vec<u8> {
    let mut out = vec![];
    for s in [name, display].into_iter().chain(blobs.iter().map(|s| s.as_str())) {
        out.extend_from_slice(&(s.len() as u32).to_le_bytes());
        out.extend_from_slice(s.as_bytes());
    }
    out
}

fn u32_at(b: &[u8], off: usize) -> u32 {
    b.get(off..off + 4).map(|s| u32::from_le_bytes(s.try_into().unwrap())).unwrap_or(0)
}

fn utf16_at(b: &[u8], off: usize) -> String {
    let Some(rest) = b.get(off..) else { return String::new() };
    let units: Vec<u16> = rest.chunks_exact(2).take(128).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|u| *u != 0).collect();
    String::from_utf16_lossy(&units)
}

fn looks_like_data(b: &[u8]) -> bool {
    b.len() >= 64 && &b[..4] == b"ASAV"
}

fn looks_like_header(b: &[u8]) -> bool {
    b.len() == HEADER_LEN && u32_at(b, 0) == 6
}

/// Does `header` describe exactly this `data`? Used to pair blobs that come without names.
fn header_matches(header: &[u8], data: &[u8]) -> bool {
    looks_like_header(header) && looks_like_data(data) && u32_at(header, 4) as usize == data.len() && u32_at(header, 16) == u32_at(data, 32) && header[28..36] == data[24..32]
}

#[derive(Clone)]
pub struct Container {
    pub name: String,
    pub display: String,
    pub blobs: Vec<(String, Vec<u8>)>,
}

impl Container {
    fn blob(&self, n: &str) -> Option<&[u8]> {
        self.blobs.iter().find(|(b, _)| b.eq_ignore_ascii_case(n)).map(|(_, d)| d.as_slice())
    }
    fn renamed(&self, name: &str) -> Container {
        Container { name: name.into(), display: name.into(), blobs: self.blobs.clone() }
    }
}

pub fn is_story(name: &str) -> bool {
    slot_number(name).is_some_and(|n| n <= 15)
}

fn slot_number(name: &str) -> Option<u32> {
    (name.len() == 8 && name.starts_with("SARC")).then(|| name[4..].parse().ok()).flatten()
}

pub fn describe(name: &str) -> String {
    match name {
        "SARC0015" => "Autoguardado".into(),
        "Player" => "Tu perfil".into(),
        "SettingsProfileSettings" => "Ajustes del juego".into(),
        n => match slot_number(n) {
            Some(i) if i < 15 => format!("Ranura {}", i + 1),
            _ => n.to_string(),
        },
    }
}

/// What can be read without decrypting anything, and whether the pair holds together.
#[derive(Clone, Serialize)]
pub struct Info {
    pub title: String,
    /// Unix seconds of the save, 0 when unknown.
    pub saved: i64,
    pub ok: bool,
    pub problems: Vec<String>,
}

fn analyze(c: &Container) -> Info {
    let mut problems = vec![];
    let (Some(data), Some(header)) = (c.blob(DATA), c.blob(HEADER)) else {
        return Info { title: String::new(), saved: 0, ok: false, problems: vec!["le falta una de sus dos partes (datos y cabecera)".into()] };
    };
    if !looks_like_data(data) {
        problems.push("los datos no son una partida del juego (no empiezan por ASAV)".into());
    }
    if header.len() != HEADER_LEN {
        problems.push(format!("la cabecera mide {} bytes y deberían ser {HEADER_LEN}", header.len()));
    } else if looks_like_data(data) {
        if u32_at(header, 4) as usize != data.len() || u32_at(header, 16) != u32_at(data, 32) || header[28..36] != data[24..32] {
            problems.push("la cabecera y los datos son de guardados distintos".into());
        }
    }
    let ts = u32_at(data, 32) as i64;
    Info { title: utf16_at(data, 40), saved: ts, ok: problems.is_empty(), problems }
}

// ---------- reading sources ----------

struct Found {
    c: Container,
    kind: &'static str,
    location: String,
    rank: u8,
}

fn latest_version(dir: &Path) -> Option<(u32, PathBuf)> {
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            let v: u32 = n.strip_prefix('v')?.parse().ok()?;
            e.path().join("manifest").is_file().then(|| (v, e.path()))
        })
        .max_by_key(|(v, _)| *v)
}

fn is_container_dir(dir: &Path) -> bool {
    let n = dir.file_name().unwrap_or_default().to_string_lossy();
    n.rsplit_once('~').is_some_and(|(_, h)| h.len() == 16 && h.chars().all(|c| c.is_ascii_hexdigit())) && latest_version(dir).is_some()
}

fn read_container_dir(dir: &Path) -> Res<Container> {
    let (_, vdir) = latest_version(dir).ok_or("sin versiones")?;
    let (name, display, names) = parse_manifest(&fs::read(vdir.join("manifest")).map_err(err("leer manifest"))?).ok_or("manifest ilegible")?;
    let mut blobs = vec![];
    for (i, b) in names.into_iter().enumerate() {
        let f = vdir.join(i.to_string());
        if fs::metadata(&f).map(|m| m.len()).unwrap_or(u64::MAX) > MAX_BLOB {
            return Err(format!("falta o es demasiado grande la parte {i}"));
        }
        blobs.push((b, fs::read(&f).map_err(err("leer una parte de la partida"))?));
    }
    Ok(Container { name, display, blobs })
}

fn read_str(r: &mut impl Read) -> Res<String> {
    let mut l = [0u8; 4];
    r.read_exact(&mut l).map_err(err("containers.index"))?;
    let n = i32::from_le_bytes(l);
    if !(0..=4096).contains(&n) {
        return Err("containers.index con una cadena no válida".into());
    }
    let mut b = vec![0u8; n as usize * 2];
    r.read_exact(&mut b).map_err(err("containers.index"))?;
    let u: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    Ok(String::from_utf16_lossy(&u).trim_end_matches('\0').to_string())
}

fn skip(r: &mut impl Read, n: usize) -> Res<()> {
    let mut b = vec![0u8; n];
    r.read_exact(&mut b).map_err(err("containers.index"))
}

fn guid_names(g: &[u8; 16]) -> Vec<String> {
    let d1 = u32::from_le_bytes(g[0..4].try_into().unwrap());
    let d2 = u16::from_le_bytes(g[4..6].try_into().unwrap());
    let d3 = u16::from_le_bytes(g[6..8].try_into().unwrap());
    let tail: String = g[8..].iter().map(|b| format!("{b:02X}")).collect();
    let n = format!("{d1:08X}{d2:04X}{d3:04X}{tail}");
    let braces = format!("{{{d1:08X}-{d2:04X}-{d3:04X}-{}-{}}}", &tail[..4], &tail[4..]);
    vec![n.clone(), n.to_lowercase(), braces.clone(), braces.to_lowercase()]
}

/// Windows Gaming Services: containers.index (version 14) and `<guid>\container.N`.
fn read_wgs(dir: &Path, warnings: &mut Vec<String>, used: &mut Vec<PathBuf>) -> Res<Vec<Container>> {
    let mut r = std::io::BufReader::new(fs::File::open(dir.join("containers.index")).map_err(err("abrir containers.index"))?);
    used.push(dir.join("containers.index"));
    let mut four = [0u8; 4];
    r.read_exact(&mut four).map_err(err("containers.index"))?;
    r.read_exact(&mut four).map_err(err("containers.index"))?;
    let count = i32::from_le_bytes(four);
    if !(0..=10000).contains(&count) {
        return Err("containers.index con un número de partidas no válido".into());
    }
    skip(&mut r, 4)?;
    read_str(&mut r)?;
    skip(&mut r, 12)?;
    read_str(&mut r)?;
    skip(&mut r, 8)?;
    let mut out = vec![];
    for _ in 0..count {
        let n1 = read_str(&mut r)?;
        let n2 = read_str(&mut r)?;
        read_str(&mut r)?;
        let mut num = [0u8; 1];
        r.read_exact(&mut num).map_err(err("containers.index"))?;
        skip(&mut r, 4)?;
        let mut g = [0u8; 16];
        r.read_exact(&mut g).map_err(err("containers.index"))?;
        skip(&mut r, 24)?;
        let name = if n1.is_empty() { n2.clone() } else { n1 };
        let Some(folder) = guid_names(&g).into_iter().map(|n| dir.join(n)).find(|p| p.is_dir()) else {
            warnings.push(format!("«{name}»: falta su carpeta en la descarga"));
            continue;
        };
        let cfile = folder.join(format!("container.{}", num[0]));
        let Ok(mut cr) = fs::File::open(&cfile) else {
            warnings.push(format!("«{name}»: falta container.{}", num[0]));
            continue;
        };
        used.push(cfile.clone());
        let mut head = [0u8; 8];
        cr.read_exact(&mut head).map_err(err("container"))?;
        let bcount = i32::from_le_bytes(head[4..8].try_into().unwrap());
        if !(0..=1000).contains(&bcount) {
            return Err(format!("«{name}»: número de partes no válido"));
        }
        let mut blobs = vec![];
        let mut complete = true;
        for _ in 0..bcount {
            let mut raw = [0u8; 160];
            cr.read_exact(&mut raw).map_err(err("container"))?;
            let units: Vec<u16> = raw[..128].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|u| *u != 0).collect();
            let bname = String::from_utf16_lossy(&units);
            let local: [u8; 16] = raw[144..160].try_into().unwrap();
            match guid_names(&local).into_iter().map(|n| folder.join(n)).find(|p| p.is_file()) {
                Some(f) if fs::metadata(&f).map(|m| m.len() <= MAX_BLOB).unwrap_or(false) => {
                    used.push(f.clone());
                    blobs.push((bname, fs::read(&f).map_err(err("leer una parte"))?));
                }
                _ => {
                    complete = false;
                    warnings.push(format!("«{name}»: falta la parte «{bname}»"));
                }
            }
        }
        if complete {
            out.push(Container { name, display: n2, blobs });
        }
    }
    Ok(out)
}

fn walk(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    out.push(dir.to_path_buf());
    if depth == 0 || out.len() > 20000 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        if e.file_type().map(|t| t.is_dir() && !t.is_symlink()).unwrap_or(false) {
            walk(&e.path(), depth - 1, out);
        }
    }
}

fn known_name(n: &str) -> Option<String> {
    let t = n.trim();
    for k in ["Player", "SettingsProfileSettings"] {
        if t.eq_ignore_ascii_case(k) {
            return Some(k.into());
        }
    }
    let up = t.to_uppercase();
    is_story(&up).then_some(up)
}

fn scan_dir(root: &Path, warnings: &mut Vec<String>) -> Vec<Found> {
    let mut dirs = vec![];
    walk(root, 12, &mut dirs);
    let rel = |p: &Path| p.strip_prefix(root).map(|r| r.display().to_string()).ok().filter(|s| !s.is_empty()).unwrap_or_else(|| root.file_name().unwrap_or_default().to_string_lossy().into_owned());
    let mut found = vec![];
    let mut used: Vec<PathBuf> = vec![];
    for d in &dirs {
        if is_container_dir(d) {
            match read_container_dir(d) {
                Ok(c) => {
                    walk_files(d, &mut used);
                    found.push(Found { c, kind: "carpeta de partidas de PC", location: rel(d), rank: 0 });
                }
                Err(e) => warnings.push(format!("{}: {e}", rel(d))),
            }
            continue;
        }
        if d.join("containers.index").is_file() {
            match read_wgs(d, warnings, &mut used) {
                Ok(cs) => found.extend(cs.into_iter().map(|c| Found { c, kind: "descarga de la nube de Xbox", location: rel(d), rank: 2 })),
                Err(e) => warnings.push(format!("{}: {e}", rel(d))),
            }
            continue;
        }
        let named = |base: &str| [base.to_string(), format!("{base}.bin"), format!("{base}.dat")].into_iter().map(|n| d.join(n)).find(|p| p.is_file());
        if let (Some(df), Some(hf)) = (named(DATA), named(HEADER)) {
            if let (Ok(data), Ok(header)) = (fs::read(&df), fs::read(&hf)) {
                used.push(df.clone());
                used.push(hf.clone());
                let folder = d.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let name = known_name(&folder).unwrap_or(folder.clone());
                found.push(Found { c: Container { name, display: folder, blobs: vec![(DATA.into(), data), (HEADER.into(), header)] }, kind: "archivos de Xbox", location: rel(d), rank: 1 });
            }
        }
    }
    // Loose blobs, paired by what the header says about its data.
    let mut datas = vec![];
    let mut headers = vec![];
    let mut seen = 0;
    'outer: for d in &dirs {
        let Ok(rd) = fs::read_dir(d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            seen += 1;
            if seen > 50_000 {
                warnings.push("demasiados archivos: dejo de buscar partidas sueltas".into());
                break 'outer;
            }
            if !p.is_file() || used.contains(&p) {
                continue;
            }
            let len = e.metadata().map(|m| m.len()).unwrap_or(0);
            if len != HEADER_LEN as u64 && !(64..=MAX_BLOB).contains(&len) {
                continue;
            }
            let Ok(b) = fs::read(&p) else { continue };
            if looks_like_header(&b) {
                headers.push((p, b));
            } else if looks_like_data(&b) {
                datas.push((p, b));
            }
        }
    }
    let mut n = 0;
    for (dp, data) in datas {
        let matches: Vec<usize> = headers.iter().enumerate().filter(|(_, (_, h))| header_matches(h, &data)).map(|(i, _)| i).collect();
        if matches.len() != 1 {
            if matches.is_empty() {
                warnings.push(format!("{}: datos sin su cabecera, no se pueden traer solos", rel(&dp)));
            }
            continue;
        }
        let (_, header) = headers.remove(matches[0]);
        let parent = dp.parent().and_then(|p| p.file_name()).unwrap_or_default().to_string_lossy().into_owned();
        let known = known_name(&parent);
        n += 1;
        let name = known.clone().unwrap_or_else(|| format!("sin-nombre-{n}"));
        found.push(Found { c: Container { name: name.clone(), display: name, blobs: vec![(DATA.into(), data), (HEADER.into(), header)] }, kind: "partes sueltas", location: rel(&dp), rank: if known.is_some() { 3 } else { 13 } });
    }
    found
}

fn walk_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk_files(&p, out);
        } else {
            out.push(p);
        }
    }
}

pub(crate) fn unzip_to_temp(zip_path: &Path) -> Res<PathBuf> {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = std::env::temp_dir().join(format!("ocaso-partida-{}-{}-{n}", crate::util::stamp(), std::process::id()));
    if let Err(e) = unzip_into(zip_path, &tmp) {
        let _ = fs::remove_dir_all(&tmp);
        return Err(e);
    }
    Ok(tmp)
}

/// Unpacks a zip into `dest`, only paths that stay inside it, at most MAX_ZIP bytes.
fn unzip_into(zip_path: &Path, tmp: &Path) -> Res<()> {
    fs::create_dir_all(tmp).map_err(err("crear una carpeta"))?;
    let f = fs::File::open(zip_path).map_err(err("abrir el zip"))?;
    let mut z = zip::ZipArchive::new(f).map_err(err("leer el zip"))?;
    let mut total = 0u64;
    for i in 0..z.len() {
        let mut e = z.by_index(i).map_err(err("leer el zip"))?;
        let Some(rel) = e.enclosed_name() else { continue };
        let out = tmp.join(rel);
        if e.is_dir() {
            fs::create_dir_all(&out).map_err(err("descomprimir"))?;
            continue;
        }
        total += e.size();
        if total > MAX_ZIP {
            return Err("el zip es demasiado grande".into());
        }
        if let Some(p) = out.parent() {
            fs::create_dir_all(p).map_err(err("descomprimir"))?;
        }
        let mut w = fs::File::create(&out).map_err(err("descomprimir"))?;
        std::io::copy(&mut e, &mut w).map_err(err("descomprimir"))?;
    }
    Ok(())
}

/// One save found in a source, as the player sees it.
#[derive(Clone, Serialize)]
pub struct Candidate {
    pub id: String,
    pub name: String,
    pub label: String,
    pub story: bool,
    pub kind: String,
    pub location: String,
    #[serde(flatten)]
    pub info: Info,
}

#[derive(Serialize)]
pub struct Scan {
    pub source: String,
    pub saves: Vec<Candidate>,
    pub warnings: Vec<String>,
}

fn id_of(c: &Container) -> String {
    let mut h = Sha256::new();
    for (n, d) in &c.blobs {
        h.update(n.as_bytes());
        h.update(d);
    }
    h.finalize().iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// Every save in `source` (a folder or a zip), once each.
fn scan_containers(source: &Path) -> Res<(Vec<(Candidate, Container)>, Vec<String>)> {
    let mut warnings = vec![];
    let is_zip = source.is_file() && source.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    let (root, tmp) = if is_zip {
        let t = unzip_to_temp(source)?;
        (t.clone(), Some(t))
    } else if source.is_dir() {
        (source.to_path_buf(), None)
    } else if source.is_file() {
        (source.parent().unwrap_or(source).to_path_buf(), None)
    } else {
        return Err(format!("no existe {}", source.display()));
    };
    let mut found = scan_dir(&root, &mut warnings);
    if let Some(t) = tmp {
        let _ = fs::remove_dir_all(t);
    }
    found.sort_by_key(|f| f.rank);
    let mut out: Vec<(Candidate, Container)> = vec![];
    let mut repeated = 0;
    for f in found {
        let id = id_of(&f.c);
        if out.iter().any(|(c, _)| c.id == id) {
            repeated += 1;
            continue;
        }
        let info = analyze(&f.c);
        out.push((Candidate { id, label: describe(&f.c.name), story: is_story(&f.c.name), name: f.c.name.clone(), kind: f.kind.into(), location: f.location, info }, f.c));
    }
    if repeated > 0 {
        warnings.push(format!("{repeated} copias repetidas de la misma partida se han juntado"));
    }
    out.sort_by(|a, b| a.0.name.cmp(&b.0.name));
    Ok((out, warnings))
}

/// One save in a source (a folder or a zip, a place's saves folder too), by the id `scan` gave
/// it, with its parts.
pub fn container_in(source: &Path, id: &str) -> Res<Container> {
    let (list, _) = scan_containers(source)?;
    list.into_iter().find(|(c, _)| c.id == id).map(|(_, c)| c).ok_or_else(|| "esa partida ya no está ahí".to_string())
}

pub fn scan(source: &Path) -> Res<Scan> {
    let (list, warnings) = scan_containers(source)?;
    Ok(Scan { source: source.display().to_string(), saves: list.into_iter().map(|(c, _)| c).collect(), warnings })
}

// ---------- where saves live: the places Ocaso can read from and write to ----------

#[derive(Clone, Serialize)]
pub struct Place {
    pub id: String,
    pub label: String,
    /// The `7952987A` folder.
    pub title_dir: String,
    pub exists: bool,
    pub stories: usize,
    /// Ocaso can write here (it knows the program that reads it).
    pub writable: bool,
}

fn local_appdata() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default()
}

fn count_stories(title_dir: &Path) -> usize {
    let base = title_dir.join("saves");
    let mut n = 0;
    let Ok(users) = fs::read_dir(&base) else { return 0 };
    for u in users.flatten() {
        let Ok(scids) = fs::read_dir(u.path()) else { continue };
        for s in scids.flatten() {
            let Ok(cs) = fs::read_dir(s.path()) else { continue };
            n += cs.flatten().filter(|c| c.file_name().to_string_lossy().split('~').next().is_some_and(is_story) && is_container_dir(&c.path())).count();
        }
    }
    n
}

/// Every place on this PC where a port keeps saves: each LarpCity port's profiles, and the
/// default folders of Darner, ReVIctory, VIctory and Mandy.
pub fn places(cfg: &crate::util::LauncherConfig) -> Vec<Place> {
    let mut v = vec![];
    let mut push = |id: String, label: String, data: PathBuf, writable: bool| {
        let td = data.join(TITLE_ID);
        let exists = td.is_dir();
        v.push(Place { id, label, stories: if exists { count_stories(&td) } else { 0 }, title_dir: td.to_string_lossy().into_owned(), exists, writable });
    };
    // VODKA keeps LarpCity's layout (data\7952987A) in its own folder.
    for p in cfg.ports.iter().filter(|p| matches!(p.kind.as_str(), "larpcity" | "vodka")) {
        let Ok(paths) = crate::util::Paths::new(&p.root) else { continue };
        for (prof, what) in [(crate::util::Profile::Main, "historia"), (crate::util::Profile::Sandbox, "sandbox"), (crate::util::Profile::Coop, "co-op")] {
            let data = paths.data_dir(prof);
            if prof != crate::util::Profile::Main && !data.is_dir() {
                continue;
            }
            push(format!("larp:{}:{}", p.id, prof.key()), format!("{}, {what}", p.name), data, true);
        }
    }
    let la = local_appdata();
    let has = |k: &str| cfg.ports.iter().any(|p| p.kind == k);
    for (id, label, data, mine) in [
        ("darner", "Darner", la.join("darner").join("data"), has("darner")),
        ("revictory", "ReVIctory", la.join("revictory").join("data"), has("revictory")),
        ("victory", "VIctory", la.join("victory").join("data"), false),
        ("mandy", "Mandy (Leonida)", la.join("Leonida").join("d3d12").join("data"), false),
    ] {
        if mine || data.join(TITLE_ID).is_dir() {
            push(id.into(), label.into(), data, mine);
        }
    }
    v
}

pub fn place(cfg: &crate::util::LauncherConfig, id: &str) -> Res<Place> {
    places(cfg).into_iter().find(|p| p.id == id).ok_or_else(|| "ese sitio de partidas ya no está".to_string())
}

/// The story saves a place holds now, to show what an import replaces.
pub fn place_saves(p: &Place) -> Vec<Candidate> {
    let saves = Path::new(&p.title_dir).join("saves");
    if !saves.is_dir() {
        return vec![];
    }
    scan_containers(&saves).map(|(l, _)| l.into_iter().map(|(c, _)| c).collect()).unwrap_or_default()
}

// ---------- writing ----------

fn scid_dir(title_dir: &Path) -> PathBuf {
    let saves = title_dir.join("saves");
    let user = fs::read_dir(&saves)
        .ok()
        .and_then(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.len() == 16 && n.chars().all(|c| c.is_ascii_hexdigit()))
                .find(|n| saves.join(n).join(SCID).is_dir())
        })
        .unwrap_or_else(|| USER.to_string());
    saves.join(user).join(SCID)
}

fn zip_into(z: &mut zip::ZipWriter<fs::File>, base: &Path, dir: &Path) -> Res<()> {
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for e in fs::read_dir(dir).map_err(err("leer partidas"))?.flatten() {
        let p = e.path();
        let rel = p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
        if p.is_dir() {
            z.add_directory(format!("{rel}/"), opts).map_err(err("comprimir"))?;
            zip_into(z, base, &p)?;
        } else {
            z.start_file(rel, opts).map_err(err("comprimir"))?;
            z.write_all(&fs::read(&p).map_err(err("leer una partida"))?).map_err(err("comprimir"))?;
        }
    }
    Ok(())
}

/// Zips a place's saves and storage into Ocaso's own backup folder. Returns the zip.
pub fn backup_place(backups: &Path, p: &Place, why: &str) -> Res<Option<PathBuf>> {
    let td = Path::new(&p.title_dir);
    if !td.join("saves").is_dir() && !td.join("storage").is_dir() {
        return Ok(None);
    }
    let dir = backups.join(p.id.replace(':', "-"));
    fs::create_dir_all(&dir).map_err(err("crear la carpeta de copias"))?;
    let name = format!("{}-{why}.zip", crate::util::stamp());
    let file = dir.join(&name);
    // Written under another name and renamed when complete: a copy that fails halfway never shows
    // up as a backup.
    let tmp = dir.join(format!("~{name}.part"));
    let written = (|| -> Res<()> {
        let mut z = zip::ZipWriter::new(fs::File::create(&tmp).map_err(err("crear la copia"))?);
        for part in ["saves", "storage"] {
            if td.join(part).is_dir() {
                zip_into(&mut z, td, &td.join(part))?;
            }
        }
        z.finish().map_err(err("cerrar la copia"))?;
        Ok(())
    })()
    .and_then(|_| fs::rename(&tmp, &file).map_err(err("guardar la copia")));
    if let Err(e) = written {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(Some(file))
}

/// Writes `c` as the next version of its container in `scid`, without removing older ones.
/// Returns the version folder written.
fn write_container(scid: &Path, c: &Container) -> Res<PathBuf> {
    let cdir = scid.join(container_folder(&c.name));
    fs::create_dir_all(&cdir).map_err(err("crear la carpeta de la partida"))?;
    let next = latest_version(&cdir).map(|(v, _)| v).unwrap_or(0).max(
        fs::read_dir(&cdir).ok().into_iter().flatten().flatten().filter_map(|e| e.file_name().to_string_lossy().strip_prefix('v')?.parse::<u32>().ok()).max().unwrap_or(0),
    ) + 1;
    let tmp = cdir.join(format!(".tmp-v{next}"));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).map_err(err("escribir la partida"))?;
    let res = (|| -> Res<()> {
        for (i, (_, d)) in c.blobs.iter().enumerate() {
            let mut f = fs::File::create(tmp.join(i.to_string())).map_err(err("escribir la partida"))?;
            f.write_all(d).map_err(err("escribir la partida"))?;
            f.sync_all().map_err(err("escribir la partida"))?;
        }
        let names: Vec<String> = c.blobs.iter().map(|(n, _)| n.clone()).collect();
        let display = if c.display.is_empty() { &c.name } else { &c.display };
        fs::write(tmp.join("manifest"), build_manifest(&c.name, display, &names)).map_err(err("escribir la partida"))?;
        fs::rename(&tmp, cdir.join(format!("v{next}"))).map_err(err("escribir la partida"))
    })();
    if let Err(e) = res {
        let _ = fs::remove_dir_all(&tmp);
        return Err(e);
    }
    Ok(cdir.join(format!("v{next}")))
}

/// One save to bring, and the slot it goes to.
#[derive(serde::Deserialize, Clone)]
pub struct Pick {
    pub id: String,
    pub to: String,
}

/// Brings the picked saves from `source` into place `p`. `with_storage` also copies the source's
/// storage folder (only from another port's folder, for a whole move).
pub fn import(source: &Path, p: &Place, picks: &[Pick], backups: &Path, with_storage: Option<&Path>) -> Res<String> {
    crate::util::ensure_no_port_running("traer partidas")?;
    if !p.writable {
        return Err(format!("Ocaso no escribe en {}: es de un programa que no gestiona", p.label));
    }
    if picks.is_empty() {
        return Err("elige al menos una partida".into());
    }
    for k in picks {
        if !(is_story(&k.to) || k.to == "Player") {
            return Err(format!("«{}» no es una ranura de partida", k.to));
        }
    }
    let mut targets: Vec<&str> = picks.iter().map(|k| k.to.as_str()).collect();
    targets.sort();
    targets.dedup();
    if targets.len() != picks.len() {
        return Err("dos partidas van a la misma ranura: elige ranuras distintas".into());
    }
    let (list, _) = scan_containers(source)?;
    let mut todo = vec![];
    for k in picks {
        let (cand, c) = list.iter().find(|(c, _)| c.id == k.id).ok_or("una de las partidas elegidas ya no está en el origen")?;
        if !cand.info.ok {
            return Err(format!("{}: {}", cand.label, cand.info.problems.join("; ")));
        }
        todo.push(c.renamed(&k.to));
    }
    let backup = backup_place(backups, p, "antes-de-traer")?;
    let td = PathBuf::from(&p.title_dir);
    let scid = scid_dir(&td);
    let mut written: Vec<PathBuf> = vec![];
    let result = (|| -> Res<()> {
        for c in &todo {
            let v = write_container(&scid, c)?;
            written.push(v.clone());
            let back = read_container_dir(v.parent().unwrap())?;
            if back.blobs != c.blobs {
                return Err(format!("{}: al leerla de nuevo no coincide", describe(&c.name)));
            }
        }
        Ok(())
    })();
    if let Err(e) = result {
        for v in &written {
            let _ = fs::remove_dir_all(v);
        }
        return Err(format!("no se ha traído nada: {e}. Tus partidas siguen como estaban."));
    }
    // Every new version reads back right: the older ones go, as the game keeps only the newest.
    for v in &written {
        let cdir = v.parent().unwrap();
        for e in fs::read_dir(cdir).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if e.path() != *v && (n.starts_with('v') && n[1..].parse::<u32>().is_ok() || n.starts_with(".tmp-")) {
                let _ = fs::remove_dir_all(e.path());
            }
        }
    }
    if let Some(from) = with_storage.filter(|f| f.is_dir()) {
        let dest = td.join("storage");
        if dest.is_dir() {
            fs::remove_dir_all(&dest).map_err(err("cambiar storage"))?;
        }
        crate::util::copy_dir(from, &dest)?;
    }
    let names: Vec<String> = todo.iter().map(|c| describe(&c.name)).collect();
    Ok(format!(
        "Traído a {}: {}.{}",
        p.label,
        names.join(", "),
        backup.map(|b| format!(" Lo que había está guardado en {}.", b.file_name().unwrap_or_default().to_string_lossy())).unwrap_or_default()
    ))
}

/// Moves everything from one place to another: every story save, the profile and storage.
pub fn move_all(from: &Place, to: &Place, backups: &Path) -> Res<String> {
    let src = Path::new(&from.title_dir).join("saves");
    let (list, _) = scan_containers(&src)?;
    let picks: Vec<Pick> = list.iter().filter(|(c, _)| (c.story || c.name == "Player") && c.info.ok).map(|(c, _)| Pick { id: c.id.clone(), to: c.name.clone() }).collect();
    if picks.is_empty() {
        return Err(format!("{} no tiene partidas que pasar", from.label));
    }
    import(&src, to, &picks, backups, Some(&Path::new(&from.title_dir).join("storage")))
}

/// Ocaso's own backups of saves, newest first.
pub fn list_backups(backups: &Path) -> Vec<(String, String, u64)> {
    let mut v = vec![];
    for d in fs::read_dir(backups).into_iter().flatten().flatten() {
        for f in fs::read_dir(d.path()).into_iter().flatten().flatten() {
            if f.path().extension().is_some_and(|e| e == "zip") {
                v.push((d.file_name().to_string_lossy().into_owned(), f.file_name().to_string_lossy().into_owned(), f.metadata().map(|m| m.len()).unwrap_or(0)));
            }
        }
    }
    v.sort_by(|a, b| b.1.cmp(&a.1));
    v
}

/// Puts a backup back in place: the current saves and storage are zipped first.
pub fn restore(backups: &Path, p: &Place, file: &str) -> Res<String> {
    crate::util::ensure_no_port_running("restaurar partidas")?;
    let zip_path = backups.join(p.id.replace(':', "-")).join(file);
    if file.contains(['/', '\\']) || !zip_path.is_file() {
        return Err("esa copia ya no está".into());
    }
    let now = backup_place(backups, p, "antes-de-restaurar")?;
    let tmp = unzip_to_temp(&zip_path)?;
    let td = PathBuf::from(&p.title_dir);
    let swapped = swap_in(&tmp, &td);
    let _ = fs::remove_dir_all(&tmp);
    swapped?;
    Ok(format!("{} vuelve a como estaba.{}", p.label, now.map(|n| format!(" Lo de antes queda en {}.", n.file_name().unwrap_or_default().to_string_lossy())).unwrap_or_default()))
}

/// Puts `from`'s saves and storage folders in place of `td`'s: each is copied beside its target first,
/// then swapped by rename, so a failure leaves the current ones as they were.
fn swap_in(from: &Path, td: &Path) -> Res<()> {
    let st = crate::util::stamp();
    let parts: Vec<&str> = ["saves", "storage"].into_iter().filter(|part| from.join(part).is_dir()).collect();
    let mut staged: Vec<PathBuf> = vec![];
    for part in &parts {
        let s = td.join(format!("{part}.restoring-{st}"));
        let _ = fs::remove_dir_all(&s);
        staged.push(s.clone());
        if let Err(e) = crate::util::copy_dir(&from.join(part), &s) {
            for s in &staged {
                let _ = fs::remove_dir_all(s);
            }
            return Err(format!("no se ha cambiado nada: {e}"));
        }
    }
    // (target, where the old one was put aside)
    let mut done: Vec<(PathBuf, Option<PathBuf>)> = vec![];
    for (part, s) in parts.iter().zip(&staged) {
        let dest = td.join(part);
        let aside = td.join(format!("{part}.before-restore-{st}"));
        let moved = if dest.exists() { fs::rename(&dest, &aside).map(|_| Some(aside.clone())) } else { Ok(None) };
        let step = match moved {
            Ok(a) => match fs::rename(s, &dest) {
                Ok(()) => Ok(a),
                Err(e) => {
                    if let Some(a) = &a {
                        let _ = fs::rename(a, &dest);
                    }
                    Err(e)
                }
            },
            Err(e) => Err(e),
        };
        match step {
            Ok(a) => done.push((dest, a)),
            Err(e) => {
                for (d, a) in done.iter().rev() {
                    let _ = fs::remove_dir_all(d);
                    if let Some(a) = a {
                        let _ = fs::rename(a, d);
                    }
                }
                for s in &staged {
                    let _ = fs::remove_dir_all(s);
                }
                return Err(format!("no se pudieron colocar las partidas ({e}): siguen como estaban"));
            }
        }
    }
    // The old ones are in the zip made before: the folders set aside can go.
    for (_, a) in &done {
        if let Some(a) = a {
            let _ = fs::remove_dir_all(a);
        }
    }
    Ok(())
}

// ---------- consoles ----------

/// Xbox: folders where Save Garage keeps the cloud saves it downloads, newest first.
pub fn xbox_downloads() -> Vec<String> {
    let dir = local_appdata().join("SaveGarage").join("xbox-cloud").join("downloads");
    let mut v: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    v.sort();
    v.reverse();
    v.into_iter().map(|p| p.to_string_lossy().into_owned()).collect()
}


#[cfg(test)]
mod tests {
    use super::*;

    fn fake_pair(ts: u32, title: &str) -> (Vec<u8>, Vec<u8>) {
        let mut data = vec![0u8; 400];
        data[..4].copy_from_slice(b"ASAV");
        data[4..8].copy_from_slice(&2u32.to_le_bytes());
        data[8..12].copy_from_slice(&1u32.to_le_bytes());
        data[24..28].copy_from_slice(&300u32.to_le_bytes());
        data[28..32].copy_from_slice(&900u32.to_le_bytes());
        data[32..36].copy_from_slice(&ts.to_le_bytes());
        for (i, u) in title.encode_utf16().enumerate() {
            data[40 + i * 2..42 + i * 2].copy_from_slice(&u.to_le_bytes());
        }
        let mut h = vec![0u8; HEADER_LEN];
        h[0..4].copy_from_slice(&6u32.to_le_bytes());
        h[4..8].copy_from_slice(&(data.len() as u32).to_le_bytes());
        h[16..20].copy_from_slice(&ts.to_le_bytes());
        h[28..36].copy_from_slice(&data[24..32].to_vec());
        for (i, u) in title.encode_utf16().enumerate() {
            h[36 + i * 2..38 + i * 2].copy_from_slice(&u.to_le_bytes());
        }
        (data, h)
    }

    #[test]
    #[ignore = "reads the real saves under OCASO_ROOT, read-only"]
    fn reads_real_saves() {
        let root = std::env::var("OCASO_ROOT").unwrap();
        let s = scan(&Path::new(&root).join("data").join(TITLE_ID).join("saves")).unwrap();
        for c in &s.saves {
            println!("{} | {} | {} | ok={} {:?}", c.name, c.label, c.info.title, c.info.ok, c.info.problems);
        }
        println!("avisos: {:?}", s.warnings);
        assert!(s.saves.iter().any(|c| c.story && c.info.ok));
    }

    #[test]
    #[ignore = "scans OCASO_SCAN, read-only"]
    fn scan_folder() {
        let s = scan(Path::new(&std::env::var("OCASO_SCAN").unwrap())).unwrap();
        for c in &s.saves {
            println!("{} | {} | {} | {} | ok={} {:?}", c.name, c.label, c.info.title, c.kind, c.info.ok, c.info.problems);
        }
        println!("avisos: {:?}", s.warnings);
    }

    #[test]
    fn fnv_matches_real_folders() {
        // Folder names seen on a real LarpCity install.
        assert_eq!(container_folder("SARC0000"), "SARC0000~f3a9b4e1a0576c96");
        assert_eq!(container_folder("Player"), "Player~333dc56ddffd8ea0");
        assert_eq!(container_folder("SettingsProfileSettings"), "SettingsProfileSettings~0b4e25fca06268d0");
    }

    #[test]
    fn xbox_files_go_into_a_port_and_read_back() {
        crate::util::TEST_IGNORE_RUNNING_GAME.store(true, std::sync::atomic::Ordering::SeqCst);
        let base = std::env::temp_dir().join(format!("ocaso-transfer-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        // An Xbox download: one folder per slot with the two named files.
        let src = base.join("xbox").join("SARC0015");
        fs::create_dir_all(&src).unwrap();
        let (d, h) = fake_pair(1_780_000_000, "(Autoguardado) Capítulo 2");
        fs::write(src.join("Save Game Data"), &d).unwrap();
        fs::write(src.join("Save Game Header"), &h).unwrap();
        // Loose blobs elsewhere, paired by content.
        let loose = base.join("xbox").join("raw_atoms");
        fs::create_dir_all(&loose).unwrap();
        let (d2, h2) = fake_pair(1_780_000_500, "Ranura nueva");
        fs::write(loose.join("a.bin"), &d2).unwrap();
        fs::write(loose.join("b.bin"), &h2).unwrap();
        let s = scan(&base.join("xbox")).unwrap();
        assert_eq!(s.saves.len(), 2, "{:?}", s.warnings);
        let auto = s.saves.iter().find(|c| c.name == "SARC0015").unwrap();
        assert!(auto.info.ok && auto.info.title.starts_with("(Autoguardado)"));
        let loose_one = s.saves.iter().find(|c| c.name != "SARC0015").unwrap();
        // A port folder with an old version of the slot that will be replaced.
        let td = base.join("port").join(TITLE_ID);
        let scid = td.join("saves").join(USER).join(SCID);
        let old = Container { name: "SARC0003".into(), display: "SARC0003".into(), blobs: vec![(DATA.into(), fake_pair(1, "vieja").0), (HEADER.into(), fake_pair(1, "vieja").1)] };
        write_container(&scid, &old).unwrap();
        let place = Place { id: "prueba".into(), label: "Prueba".into(), title_dir: td.to_string_lossy().into_owned(), exists: true, stories: 1, writable: true };
        let backups = base.join("copias");
        let msg = import(&base.join("xbox"), &place, &[Pick { id: auto.id.clone(), to: "SARC0015".into() }, Pick { id: loose_one.id.clone(), to: "SARC0003".into() }], &backups, None).unwrap();
        assert!(msg.contains("Autoguardado") && msg.contains("Ranura 4"), "{msg}");
        let slot3 = scid.join(container_folder("SARC0003"));
        let back = read_container_dir(&slot3).unwrap();
        assert_eq!(back.blob(DATA).unwrap(), d2.as_slice());
        assert_eq!(fs::read_dir(&slot3).unwrap().count(), 1, "only the newest version stays");
        assert_eq!(list_backups(&backups).len(), 1, "what was there is zipped first");
        // The port folder is itself a source now, and reads the same saves.
        let again = place_saves(&place);
        assert_eq!(again.len(), 2);
        // A broken pair is refused and nothing is written.
        let bad = base.join("malo").join("SARC0001");
        fs::create_dir_all(&bad).unwrap();
        fs::write(bad.join("Save Game Data"), &d).unwrap();
        fs::write(bad.join("Save Game Header"), &h2).unwrap();
        let sb = scan(&base.join("malo")).unwrap();
        assert!(!sb.saves[0].info.ok);
        assert!(import(&base.join("malo"), &place, &[Pick { id: sb.saves[0].id.clone(), to: "SARC0001".into() }], &backups, None).is_err());
        assert!(!scid.join(container_folder("SARC0001")).exists());
        // Restoring puts the old slot back.
        let (_, file, _) = list_backups(&backups).into_iter().next().unwrap();
        restore(&backups, &place, &file).unwrap();
        assert_eq!(read_container_dir(&slot3).unwrap().blob(DATA).unwrap(), old.blob(DATA).unwrap());
        let mut left: Vec<String> = fs::read_dir(&td).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["saves"], "nothing set aside is left behind");
        assert!(list_backups(&backups).iter().all(|(_, f, _)| !f.starts_with('~')));
        let _ = fs::remove_dir_all(&base);
    }
}
