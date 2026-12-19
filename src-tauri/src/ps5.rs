//! PS5 story saves -> the PC (Xbox) save format, done by Ocaso itself.
//!
//! A port of the conversion in Noamb15/gta6-ps5-to-victory (MIT), which follows alfizari's
//! gta6_save_tool.py. Both consoles use the same encryption: the encrypted data is copied as it is;
//! only the header's format version (1 = PS5, 2 = Xbox) and its checksum change, and the 32-byte
//! integrity trailer is rebuilt. The result is decrypted again and must match the PS5 save exactly.
//!
//! The crypto values (AES key and counter, the trailer's SHA-256 states) are not in this repo:
//! gta6_save_tool.py has no license, so it is downloaded from one fixed commit, checked against its
//! SHA-256, kept in Ocaso's tools folder and the values are read from it. The PS5 save is only read.

use crate::util::{err, Res};
use aes::Aes256;
use ctr::cipher::{KeyIvInit, StreamCipher};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const TOOL_URL: &str = "https://raw.githubusercontent.com/alfizari/GTA-6-Save-decrypt/ea3b8f4b83cd50c49c253016258994c5e912d7a9/gta6_save_tool.py";
pub const TOOL_SHA256: &str = "c3d68ab1112b276d2bb91ceab80ad757e29e5216860b111b9e23ed3574605be4";

// ---------- the crypto values ----------

#[derive(Clone)]
pub struct Params {
    key: [u8; 32],
    counter: [u8; 16],
    inner: [u32; 8],
    outer: [u32; 8],
}

fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// Loads gta6_save_tool.py from `tools` (downloading and checking it the first time) and reads it.
pub fn load_params(tools: &Path) -> Res<Params> {
    let path = tools.join("gta6-save-decrypt").join("gta6_save_tool.py");
    let mut data = fs::read(&path).ok().filter(|d| sha256_hex(d) == TOOL_SHA256);
    if data.is_none() {
        let d = reqwest::blocking::Client::builder()
            .user_agent("Ocaso")
            .build()
            .and_then(|c| c.get(TOOL_URL).send())
            .and_then(|r| r.error_for_status())
            .and_then(|r| r.bytes())
            .map_err(|e| format!("no se pudo descargar la herramienta de descifrado: {e}"))?
            .to_vec();
        if sha256_hex(&d) != TOOL_SHA256 {
            return Err("la herramienta de descifrado descargada no es la versión revisada: no la uso".into());
        }
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(err("crear la carpeta de herramientas"))?;
        }
        fs::write(&path, &d).map_err(err("guardar la herramienta de descifrado"))?;
        data = Some(d);
    }
    parse_params(&String::from_utf8_lossy(&data.unwrap()))
}

/// Reads SAVE_KEY, INITIAL_COUNTER, INNER_STATE and OUTER_STATE from the (hash-checked) file text.
fn parse_params(text: &str) -> Res<Params> {
    let bad = |what: &str| format!("gta6_save_tool.py: no se pudo leer {what}");
    let hex_bytes = |name: &str, n: usize| -> Res<Vec<u8>> {
        let tag = format!("{name} = bytes.fromhex(\"");
        let start = text.find(&tag).ok_or_else(|| bad(name))? + tag.len();
        let end = text[start..].find('"').ok_or_else(|| bad(name))? + start;
        let h = &text[start..end];
        let v: Option<Vec<u8>> = (0..h.len()).step_by(2).map(|i| h.get(i..i + 2).and_then(|x| u8::from_str_radix(x, 16).ok())).collect();
        v.filter(|v| v.len() == n).ok_or_else(|| bad(name))
    };
    let words = |name: &str| -> Res<[u32; 8]> {
        let tag = format!("{name} = (");
        let start = text.find(&tag).ok_or_else(|| bad(name))? + tag.len();
        let end = text[start..].find(')').ok_or_else(|| bad(name))? + start;
        let v: Option<Vec<u32>> = text[start..end]
            .split(',')
            .map(|w| w.trim())
            .filter(|w| !w.is_empty())
            .map(|w| w.strip_prefix("0x").or_else(|| w.strip_prefix("0X")).and_then(|x| u32::from_str_radix(x, 16).ok()))
            .collect();
        v.and_then(|v| v.try_into().ok()).ok_or_else(|| bad(name))
    };
    Ok(Params {
        key: hex_bytes("SAVE_KEY", 32)?.try_into().unwrap(),
        counter: hex_bytes("INITIAL_COUNTER", 16)?.try_into().unwrap(),
        inner: words("INNER_STATE")?,
        outer: words("OUTER_STATE")?,
    })
}

// ---------- the ASAV container ----------

const HDR: usize = 0x170;
const TAG: usize = 32;
const JOAAT_SEED: u32 = 0x4BF6_72ED;
const ENCRYPTED: u32 = 0x80;
const INTEGRITY: u32 = 0x100;
const OFF_CHECKSUM: usize = 0x160;
const BODY_MAGIC: &[u8] = b"{\"CodeSaveBlocks\":[";

pub struct Header {
    pub version: u32,
    pub flags: u32,
    pub clear: u32,
    pub decoded: u32,
    pub timestamp: u64,
    #[allow(dead_code)] // shown by the tests
    pub title: String,
    pub slot: String,
    pub stored: u32,
    pub checksum_ok: bool,
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn put_u32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

/// Jenkins one-at-a-time over *signed* bytes.
fn joaat_signed(data: &[u8], seed: u32) -> u32 {
    let mut x = seed;
    for &c in data {
        x = x.wrapping_add(c as i8 as i32 as u32);
        x = x.wrapping_add(x << 10);
        x ^= x >> 6;
    }
    x = x.wrapping_add(x << 3);
    x ^= x >> 11;
    x.wrapping_add(x << 15)
}

/// The header checksum (at 0x160): Jenkins over the 0x170-byte header with the checksum zeroed.
pub(crate) fn header_checksum(hdr: &[u8]) -> u32 {
    let mut h = hdr[..HDR].to_vec();
    h[OFF_CHECKSUM..OFF_CHECKSUM + 4].fill(0);
    joaat_signed(&h, JOAAT_SEED)
}

pub fn parse_header(raw: &[u8]) -> Res<Header> {
    if raw.len() < HDR || &raw[..4] != b"ASAV" {
        return Err("no es una partida de GTA VI (ASAV)".into());
    }
    if u32_at(raw, 0x14) as usize != HDR {
        return Err("cabecera de partida con un tamaño desconocido".into());
    }
    let units: Vec<u16> = raw[0x28..0x128].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let title: String = char::decode_utf16(units).map(|r| r.unwrap_or('\u{FFFD}')).collect();
    let slot_raw = &raw[0x128..0x160];
    let slot_end = slot_raw.iter().position(|&b| b == 0).unwrap_or(slot_raw.len());
    Ok(Header {
        version: u32_at(raw, 0x04),
        flags: u32_at(raw, 0x10),
        clear: u32_at(raw, 0x18),
        decoded: u32_at(raw, 0x1C),
        timestamp: u64::from_le_bytes(raw[0x20..0x28].try_into().unwrap()),
        title: title.split('\0').next().unwrap_or("").to_string(),
        slot: String::from_utf8_lossy(&slot_raw[..slot_end]).into_owned(),
        stored: u32_at(raw, 0x168),
        checksum_ok: u32_at(raw, OFF_CHECKSUM) == header_checksum(raw),
    })
}

/// SHA-256 continued from a state that has already absorbed one 64-byte block.
fn sha256_resume(state: &[u32; 8], message: &[u8]) -> [u8; 32] {
    let mut st = *state;
    let total = 64u64 + message.len() as u64;
    let mut padded = message.to_vec();
    padded.push(0x80);
    let zeros = (56 + 64 - ((total + 1) % 64) as usize) % 64;
    padded.extend(std::iter::repeat(0u8).take(zeros));
    padded.extend_from_slice(&total.wrapping_mul(8).to_be_bytes());
    let blocks: Vec<sha2::digest::generic_array::GenericArray<u8, sha2::digest::consts::U64>> =
        padded.chunks_exact(64).map(|c| sha2::digest::generic_array::GenericArray::clone_from_slice(c)).collect();
    sha2::compress256(&mut st, &blocks);
    let mut out = [0u8; 32];
    for (i, w) in st.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&w.to_be_bytes());
    }
    out
}

/// The 32-byte integrity trailer over (header + padded ciphertext).
fn save_tag(p: &Params, covered: &[u8]) -> [u8; 32] {
    let inner = sha256_resume(&p.inner, covered);
    sha256_resume(&p.outer, &inner)
}

fn ctr_crypt(p: &Params, data: &[u8]) -> Vec<u8> {
    let mut out = data.to_vec();
    let mut c = ctr::Ctr128BE::<Aes256>::new(&p.key.into(), &p.counter.into());
    c.apply_keystream(&mut out);
    out
}

fn pkcs7_unpad(data: &[u8]) -> Option<&[u8]> {
    if data.is_empty() || data.len() % 16 != 0 {
        return None;
    }
    let n = *data.last().unwrap() as usize;
    if n == 0 || n > 16 || data[data.len() - n..].iter().any(|&b| b as usize != n) {
        return None;
    }
    Some(&data[..data.len() - n])
}

/// Raw LZ4 block decoder.
fn lz4_decompress(s: &[u8]) -> Res<Vec<u8>> {
    let at = |i: usize| s.get(i).copied().ok_or_else(|| "LZ4 cortado".to_string());
    let mut o: Vec<u8> = Vec::with_capacity(s.len() * 4);
    let (mut i, n) = (0usize, s.len());
    while i < n {
        let t = s[i];
        i += 1;
        let mut l = (t >> 4) as usize;
        if l == 15 {
            loop {
                let b = at(i)?;
                i += 1;
                l += b as usize;
                if b != 255 {
                    break;
                }
            }
        }
        let end = (i + l).min(n);
        if i < n {
            o.extend_from_slice(&s[i..end]);
        }
        i += l;
        if i >= n {
            break;
        }
        let off = at(i)? as usize | ((at(i + 1)? as usize) << 8);
        i += 2;
        let mut m = (t & 15) as usize;
        if m == 15 {
            loop {
                let b = at(i)?;
                i += 1;
                m += b as usize;
                if b != 255 {
                    break;
                }
            }
        }
        m += 4;
        if off == 0 || off > o.len() {
            return Err(format!("desplazamiento LZ4 no válido ({off})"));
        }
        let start = o.len() - off;
        if off >= m {
            o.extend_from_within(start..start + m);
        } else {
            for k in 0..m {
                let b = o[start + k];
                o.push(b);
            }
        }
    }
    if i != n {
        return Err("el LZ4 no termina bien".into());
    }
    Ok(o)
}

/// First key of a JSON value, the way Python's next(iter(x)) sees it.
fn first_item(v: &serde_json::Value) -> Option<String> {
    match v {
        serde_json::Value::Object(m) => m.keys().next().cloned(),
        serde_json::Value::Array(a) => a.first().and_then(|x| x.as_str()).map(|s| s.to_string()),
        serde_json::Value::String(s) => s.chars().next().map(|c| c.to_string()),
        _ => None,
    }
}

/// The decrypted save data (JSAV) is whole: every block indexed where it says, the JSON body complete.
fn jsav_ok(jsav: &[u8]) -> Res<bool> {
    if jsav.len() < 16 || &jsav[..4] != b"JSAV" {
        return Err("lo descifrado no es una partida (JSAV)".into());
    }
    if u32_at(jsav, 4) != 3 {
        return Err(format!("formato de partida {} desconocido", u32_at(jsav, 4)));
    }
    let (nc, ns) = (u32_at(jsav, 8) as usize, u32_at(jsav, 12) as usize);
    for k in 0..nc + ns {
        let at = 16 + 20 * k;
        if at + 20 > jsav.len() {
            return Ok(false);
        }
        let h = u32_at(jsav, at);
        let (off, sz) = (u32_at(jsav, at + 12) as usize, u32_at(jsav, at + 16) as usize);
        let lo = off.min(jsav.len());
        let hi = off.saturating_add(sz).min(jsav.len()).max(lo);
        let good = serde_json::from_slice::<serde_json::Value>(&jsav[lo..hi])
            .ok()
            .and_then(|blk| match blk {
                serde_json::Value::Object(m) => m.values().next().cloned(),
                _ => None,
            })
            .and_then(|inner| first_item(&inner))
            .is_some_and(|key| key == format!("$0x{h:08x}"));
        if !good {
            return Ok(false);
        }
    }
    let Some(bs) = jsav.windows(BODY_MAGIC.len()).position(|w| w == BODY_MAGIC) else { return Ok(false) };
    let mut body = &jsav[bs..];
    while let Some((&0, rest)) = body.split_last() {
        body = rest;
    }
    let Ok(doc) = serde_json::from_slice::<serde_json::Value>(body) else { return Ok(false) };
    let count = |k: &str| doc.get(k).map(|v| v.as_array().map(|a| a.len()).unwrap_or(usize::MAX)).unwrap_or(0);
    Ok(count("CodeSaveBlocks") == nc && count("ScriptSaveBlocks") == ns)
}

struct Decrypted {
    ok: bool,
    tag_ok: Option<bool>,
    jsav: Vec<u8>,
}

/// Header + integrity trailer + decrypt + unpad + LZ4 + JSAV check.
fn decrypt(p: &Params, raw: &[u8]) -> Res<Decrypted> {
    let hdr = parse_header(raw)?;
    let trailer = if hdr.flags & (ENCRYPTED | INTEGRITY) != 0 { TAG } else { 0 };
    let end = hdr.stored as usize;
    if end > raw.len() || end < HDR + trailer {
        return Err("la longitud guardada no cabe en el archivo".into());
    }
    let ct = &raw[HDR..end - trailer];
    if hdr.flags & ENCRYPTED != 0 && (ct.is_empty() || ct.len() % 16 != 0) {
        return Err("los datos cifrados no tienen un tamaño válido".into());
    }
    let tag_ok = (hdr.flags & INTEGRITY != 0).then(|| save_tag(p, &raw[..end - TAG])[..] == raw[end - TAG..end]);
    let (comp, pad_ok) = if hdr.flags & ENCRYPTED != 0 {
        let plain = ctr_crypt(p, ct);
        match pkcs7_unpad(&plain) {
            Some(c) => (c.to_vec(), true),
            None => (plain, false),
        }
    } else {
        (ct.to_vec(), true)
    };
    let clear_ok = HDR + comp.len() == hdr.clear as usize;
    let jsav = lz4_decompress(&comp)?;
    let size_ok = jsav.len() + HDR == hdr.decoded as usize;
    let ok = hdr.checksum_ok && pad_ok && tag_ok != Some(false) && clear_ok && size_ok && jsav_ok(&jsav)?;
    Ok(Decrypted { ok, tag_ok, jsav })
}

/// Rebuilds a story save for the other platform (`from` -> `to`; 1 = PS5, 2 = Xbox). The encrypted
/// data is copied unchanged; the result is decrypted again and must match exactly.
pub fn convert(p: &Params, raw: &[u8], from: u32, to: u32) -> Res<(Vec<u8>, Header)> {
    let hdr = parse_header(raw)?;
    if hdr.version != from || hdr.flags != 0x180 || !hdr.checksum_ok {
        return Err(format!("{}: no es una partida de historia que se pueda convertir", hdr.slot));
    }
    let end = hdr.stored as usize;
    let before = decrypt(p, raw)?;
    if !before.ok {
        return Err(format!("{}: no pasa sus propias comprobaciones (¿dañada?)", hdr.slot));
    }
    let mut f = raw[..HDR].to_vec();
    put_u32(&mut f, 0x04, to);
    let c = header_checksum(&f);
    put_u32(&mut f, OFF_CHECKSUM, c);
    f.extend_from_slice(&raw[HDR..end - TAG]); // the encrypted data, unchanged
    let tag = save_tag(p, &f);
    f.extend_from_slice(&tag); // the new integrity trailer
    let after = decrypt(p, &f)?;
    if !(after.ok && after.tag_ok == Some(true) && after.jsav == before.jsav) {
        return Err(format!("{}: la partida convertida no pasó la comprobación", hdr.slot));
    }
    Ok((f, hdr))
}

// ---------- the PC (Xbox) container files ----------

/// The 296-byte "Save Game Header" (file '1') for a slot whose data file ('0') is f0.
pub fn header_file(f0: &[u8]) -> Vec<u8> {
    let mut f1 = vec![0u8; 0x128];
    put_u32(&mut f1, 0x00, 6);
    put_u32(&mut f1, 0x04, f0.len() as u32);
    put_u32(&mut f1, 0x08, joaat_signed(f0, 0));
    f1[0x10..0x18].copy_from_slice(&f0[0x20..0x28]); // timestamp
    f1[0x18..0x1C].copy_from_slice(&f0[0x154..0x158]); // slot info
    f1[0x1C..0x20].copy_from_slice(&f0[0x18..0x1C]); // compressed size
    f1[0x20..0x24].copy_from_slice(&f0[0x1C..0x20]); // decompressed size
    f1[0x24..0x124].copy_from_slice(&f0[0x28..0x128]); // title (UTF-16)
    let mut h = 0u32;
    for (a, b) in [(0x10, 0x18), (0x24, 0x124), (0x18, 0x1C), (0x1C, 0x20), (0x20, 0x24), (0x08, 0x0C)] {
        h = joaat_signed(&f1[a..b], h);
    }
    put_u32(&mut f1, 0x0C, h);
    f1
}

pub fn manifest(name: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for s in [name, name, "Save Game Data", "Save Game Header"] {
        out.extend_from_slice(&(s.len() as u32).to_le_bytes());
        out.extend_from_slice(s.as_bytes());
    }
    out
}

// ---------- reading the PS5 save ----------

/// The encrypted save inside a "SLAYER1" file (chives.dat), if it is one.
fn unwrap_slayer(data: &[u8]) -> Option<Vec<u8>> {
    if !data.starts_with(b"SLAYER1\0") {
        return None;
    }
    let mut at = 12usize;
    while at + 4 <= data.len() {
        let name_len = u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize;
        at += 4 + name_len;
        let size = u64::from_le_bytes(data.get(at..at + 8)?.try_into().ok()?) as usize;
        at += 8;
        let body = data.get(at..at.checked_add(size)?)?;
        if body.starts_with(b"ASAV") {
            return Some(body.to_vec());
        }
        at += size;
    }
    None
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else if fs::metadata(&p).is_ok_and(|m| m.len() < 64 << 20) {
            out.push(p);
        }
    }
}

/// Every PS5 story save under `dir`: {slot: [(label, raw)]}, the main copy first, then the newest.
///   manual saves:  sdimg_SAVEDATASARCnnnn/SARCnnnn
///   the autosave:  sdimg_sce_sdmemory/memory.dat (the save is at its start)
///   backup copies: sdimg_sce_bu_* (used only if the main copy is missing or damaged)
fn read_ps5(dir: &Path) -> Res<(BTreeMap<String, Vec<(String, Vec<u8>)>>, Vec<String>)> {
    let mut files = vec![];
    walk(dir, &mut files);
    let mut found: BTreeMap<String, Vec<((bool, u64), String, Vec<u8>)>> = BTreeMap::new();
    let mut notes = vec![];
    for f in files {
        let Ok(data) = fs::read(&f) else { continue };
        let data = unwrap_slayer(&data).unwrap_or(data);
        let short = f.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let skip = data.iter().take_while(|b| [0xEF, 0xBB, 0xBF, b' ', b'\r', b'\n', b'\t'].contains(b)).count();
        if data.starts_with(b"JSAV") || data[skip..].starts_with(BODY_MAGIC) {
            notes.push(format!("{short} ya está descifrado del todo: hace falta el zip tal cual lo da Garlic («Export All Decrypted»)"));
            continue;
        }
        let Ok(hdr) = parse_header(&data) else { continue };
        if !hdr.slot.starts_with("SARC") {
            continue; // the profile and settings: the PC keeps its own
        }
        match (hdr.version, hdr.flags) {
            (2, _) => notes.push(format!("{short} ({}) ya es una partida de Xbox/PC, no de PS5", hdr.slot)),
            (1, 0x180) => {
                let backup = f.to_string_lossy().replace('\\', "/").contains("sce_bu");
                let label = if backup { format!("{short} (copia de seguridad de la PS5)") } else { short };
                found.entry(hdr.slot.clone()).or_default().push(((!backup, hdr.timestamp), label, data));
            }
            (1, fl) => notes.push(format!("{short} ({}) tiene un formato raro (0x{fl:X}): no lo convierto", hdr.slot)),
            (v, _) => notes.push(format!("{short} ({}) usa el formato {v}, que aún no conozco (¿actualización nueva del juego?)", hdr.slot)),
        }
    }
    notes.sort();
    notes.dedup();
    let mut out = BTreeMap::new();
    for (slot, mut c) in found {
        c.sort_by(|a, b| b.0.cmp(&a.0));
        out.insert(slot, c.into_iter().map(|(_, l, d)| (l, d)).collect());
    }
    Ok((out, notes))
}

#[derive(serde::Serialize)]
pub struct Converted {
    /// A folder in the PC save layout (saves\<user>\<scid>\<slot>~<fnv>\v1\{0,1,manifest}).
    pub folder: String,
    pub slots: Vec<String>,
    pub skipped: Vec<String>,
    pub notes: Vec<String>,
}

/// The whole conversion: reads the decrypted PS5 save (a folder, a zip or one file) and writes
/// the converted slots into a new folder that transfer::scan reads. The PS5 save is not changed.
pub fn convert_save(tools: &Path, ps5: &Path, unpack: impl Fn(&Path) -> Res<PathBuf>, progress: impl Fn(&str)) -> Res<Converted> {
    if !ps5.exists() {
        return Err(format!("no existe {}", ps5.display()));
    }
    let lower = ps5.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    if lower.ends_with(".zip") && !lower.contains("dec") {
        return Err("esa parece la copia cifrada (PPSA38500_saves.zip). Hace falta la descifrada: en Garlic, «Export All Decrypted» (PPSA38500_saves_dec.zip)".into());
    }
    progress("preparando el descifrado");
    let p = load_params(tools)?;
    progress("leyendo la partida de PS5");
    let (src, temp) = if ps5.is_dir() {
        (ps5.to_path_buf(), None)
    } else if lower.ends_with(".zip") {
        let t = unpack(ps5)?;
        (t.clone(), Some(t))
    } else {
        let t = std::env::temp_dir().join(format!("ocaso-ps5-in-{}", crate::util::stamp()));
        fs::create_dir_all(&t).map_err(err("crear una carpeta temporal"))?;
        fs::copy(ps5, t.join(ps5.file_name().unwrap_or_default())).map_err(err("leer la partida"))?;
        (t.clone(), Some(t))
    };
    let read = read_ps5(&src);
    if let Some(t) = temp {
        let _ = fs::remove_dir_all(t);
    }
    let (found, notes) = read?;
    if found.is_empty() {
        let why = if notes.is_empty() {
            "No hay partidas de historia de PS5 (archivos SARC). Hace falta tu partida de PS5 ya descifrada: en Garlic, «Export All Decrypted», que da PPSA38500_saves_dec.zip con carpetas como sdimg_SAVEDATASARC0000.".to_string()
        } else {
            format!("No hay partidas de PS5 que se puedan usar: {}", notes.join("; "))
        };
        return Err(why);
    }
    progress("convirtiendo");
    let out = std::env::temp_dir().join(format!("ocaso-ps5-{}", crate::util::stamp()));
    let base = out.join("saves").join(crate::transfer::USER).join(crate::transfer::SCID);
    let (mut slots, mut skipped) = (vec![], vec![]);
    for (name, copies) in &found {
        let mut done = false;
        for (_, raw) in copies {
            if let Ok((f0, _)) = convert(&p, raw, 1, 2) {
                let dir = base.join(format!("{name}~{:016x}", crate::transfer::fnv1a64(name))).join("v1");
                fs::create_dir_all(&dir).map_err(err("crear la carpeta de la partida convertida"))?;
                fs::write(dir.join("0"), &f0).map_err(err("guardar la partida convertida"))?;
                fs::write(dir.join("1"), header_file(&f0)).map_err(err("guardar la partida convertida"))?;
                fs::write(dir.join("manifest"), manifest(name)).map_err(err("guardar la partida convertida"))?;
                slots.push(name.clone());
                done = true;
                break;
            }
        }
        if !done {
            skipped.push(name.clone());
        }
    }
    if slots.is_empty() {
        let _ = fs::remove_dir_all(&out);
        return Err(format!("no se pudo convertir ninguna partida ({}): puede que estén dañadas o sean de una versión del juego que aún no se conoce", skipped.join(", ")));
    }
    Ok(Converted { folder: out.to_string_lossy().into_owned(), slots, skipped, notes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_pieces() {
        assert_eq!(manifest("SARC0001").len(), 4 * 4 + 8 + 8 + 14 + 16);
        // A literal-only LZ4 block: 0x50 = 5 literals, no match.
        assert_eq!(lz4_decompress(&[0x50, b'h', b'o', b'l', b'a', b'!']).unwrap(), b"hola!");
        assert!(parse_params("SAVE_KEY = bytes.fromhex(\"00\")").is_err());
        assert!(unwrap_slayer(b"nope").is_none());
    }

    /// Read-only, with the real PC saves in OCASO_ROOT and the real crypto values (downloaded and
    /// checked into a temp folder): a PC save turned into a PS5 one (1) and back (2) must come
    /// back byte for byte, and its rebuilt "Save Game Header" must equal the game's own.
    #[test]
    #[ignore = "real saves in OCASO_ROOT, downloads gta6_save_tool.py"]
    fn real_round_trip() {
        let root = PathBuf::from(std::env::var("OCASO_ROOT").unwrap());
        let tools = std::env::temp_dir().join("ocaso-ps5-test-tools");
        let p = load_params(&tools).unwrap();
        let saves = root.join("data").join("7952987A").join("saves");
        let mut dirs = vec![];
        walk(&saves, &mut dirs);
        let mut checked = 0;
        for f0p in dirs.iter().filter(|f| f.file_name().is_some_and(|n| n == "0")) {
            let raw = fs::read(f0p).unwrap();
            let Ok(h) = parse_header(&raw) else { continue };
            if !h.slot.starts_with("SARC") {
                continue;
            }
            let (ps5, _) = convert(&p, &raw, 2, 1).unwrap();
            let (back, _) = convert(&p, &ps5, 1, 2).unwrap();
            assert!(back == raw[..h.stored as usize], "{} no vuelve igual", h.slot);
            let f1 = fs::read(f0p.with_file_name("1")).unwrap();
            assert_eq!(header_file(&raw), f1, "{}: cabecera distinta", h.slot);
            println!("{} ({}) ok: PC -> PS5 -> PC idéntico, cabecera idéntica", h.slot, h.title);
            checked += 1;
        }
        assert!(checked > 0);
    }

    /// The whole path a Garlic zip takes, built from the real PC saves turned into PS5 ones:
    /// sdimg_SAVEDATASARCnnnn/SARCnnnn, the autosave at the start of a 2 MB memory.dat and a
    /// damaged main copy with a good PS5 backup. The result must read as valid saves in «traer partida».
    #[test]
    #[ignore = "real saves in OCASO_ROOT, downloads gta6_save_tool.py"]
    fn real_garlic_zip() {
        let root = PathBuf::from(std::env::var("OCASO_ROOT").unwrap());
        let tools = std::env::temp_dir().join("ocaso-ps5-test-tools");
        let p = load_params(&tools).unwrap();
        let mut files = vec![];
        walk(&root.join("data").join("7952987A").join("saves"), &mut files);
        let dump = std::env::temp_dir().join(format!("ocaso-ps5-dump-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dump);
        let mut want = vec![];
        for f in files.iter().filter(|f| f.file_name().is_some_and(|n| n == "0")) {
            let raw = fs::read(f).unwrap();
            let Ok(h) = parse_header(&raw) else { continue };
            if !h.slot.starts_with("SARC") || want.contains(&h.slot) {
                continue;
            }
            let (ps5, _) = convert(&p, &raw, 2, 1).unwrap();
            if h.slot == "SARC0015" {
                let d = dump.join("sdimg_sce_sdmemory");
                fs::create_dir_all(&d).unwrap();
                let mut mem = ps5.clone();
                mem.resize(2 << 20, 0);
                fs::write(d.join("memory.dat"), mem).unwrap();
            } else if h.slot == "SARC0001" {
                // damaged main copy, good backup copy
                let d = dump.join(format!("sdimg_SAVEDATA{}", h.slot));
                fs::create_dir_all(&d).unwrap();
                let mut bad = ps5.clone();
                bad[HDR + 40] ^= 0xFF;
                fs::write(d.join(&h.slot), bad).unwrap();
                let b = dump.join(format!("sdimg_sce_bu_SAVEDATA{}", h.slot));
                fs::create_dir_all(&b).unwrap();
                fs::write(b.join(&h.slot), &ps5).unwrap();
            } else {
                let d = dump.join(format!("sdimg_SAVEDATA{}", h.slot));
                fs::create_dir_all(&d).unwrap();
                fs::write(d.join(&h.slot), &ps5).unwrap();
            }
            want.push(h.slot.clone());
        }
        want.sort();
        let zip = std::env::temp_dir().join(format!("PPSA38500_saves_dec-{}.zip", std::process::id()));
        {
            let mut w = zip::ZipWriter::new(fs::File::create(&zip).unwrap());
            let mut all = vec![];
            walk(&dump, &mut all);
            for f in all {
                let rel = f.strip_prefix(&dump).unwrap().to_string_lossy().replace('\\', "/");
                w.start_file(rel, zip::write::SimpleFileOptions::default()).unwrap();
                std::io::Write::write_all(&mut w, &fs::read(&f).unwrap()).unwrap();
            }
            w.finish().unwrap();
        }
        let c = convert_save(&tools, &zip, crate::transfer::unzip_to_temp, |_| ()).unwrap();
        assert_eq!(c.slots, want);
        assert!(c.skipped.is_empty(), "{:?}", c.skipped);
        let scan = crate::transfer::scan(Path::new(&c.folder)).unwrap();
        for s in &scan.saves {
            println!("{} | {} | ok={}", s.name, s.info.title, s.info.ok);
            assert!(s.info.ok, "{} no es válida: {:?}", s.name, s.info.problems);
        }
        assert_eq!(scan.saves.len(), want.len());
        let _ = fs::remove_dir_all(&dump);
        let _ = fs::remove_file(&zip);
        let _ = fs::remove_dir_all(&c.folder);
        let _ = fs::remove_dir_all(tools);
    }
}
