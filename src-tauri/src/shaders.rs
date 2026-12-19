//! VODKA's shader caches seen from Ocaso: what is in them, whether the installed VODKA can reuse
//! them, which files are damaged, whether `shader-replace\` is the pack VODKA published, and
//! VODKA's own shader preparation (`vodka.exe prepare-shaders`) run with its real progress.
//!
//! Everything here follows what VODKA 0.7.5 itself writes and reads (sources cited per item, paths
//! relative to the VODKA repository). Nothing is copied from it: the formats are read the way its
//! code describes them. Ocaso never deletes the cache: a damaged entry is one VODKA itself takes as
//! missing and compiles again, so it is only reported.

use crate::util::{err, hidden_command, stamp, Paths, Res};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

// ---------------------------------------------------------------------------------------------
// shader-replace\
// ---------------------------------------------------------------------------------------------

/// One digest over the sorted release manifest of `shader-replace\` (each name, a NUL byte, then
/// the binary SHA-256 of the file), of the current pack: VODKA 0.8.1 launcher/src-tauri/src/
/// pcsetup.rs:32-37 ("the published v0.7.7 pack", the same in 0.8.0 and 0.8.1).
pub const SHADER_PACK_SHA256: &str = "07c01fdb1554eda6d3cd1116d094bc9f6fa619722bcd6c1bfff40d2850d57ebf";
/// The Blackwell variant that is part of the fingerprint. pcsetup.rs:31, scripts/build-release.ps1:338-352.
pub const SHADOW_OD: &str = "nvidia-od/191ecaed66eea3b1.compute.dxil";
/// The release whose launcher pins that fingerprint (VODKA 0.8.0, kept in 0.8.1). The checks go
/// by PACKS; the tests and the real-package check use this one.
#[cfg(test)]
pub const PACK_VERSION: &str = "v0.8.0";
/// The replacement VODKA 0.7.7 added (a water shader, only its .dxil): not in the 0.7.5/0.7.6 pack.
pub const ADDED_IN_077: &[&str] = &["6f225b641c5b0708.compute.dxil"];

/// One published `shader-replace\` pack and the VODKA releases that ship it.
#[derive(Debug, PartialEq)]
pub struct Pack {
    pub first: [u64; 3],
    pub last: [u64; 3],
    /// Its fingerprint, as that release's launcher pins it.
    pub sha256: &'static str,
    /// It carries ADDED_IN_077.
    pub with_077: bool,
    /// The releases, for the interface ("0.7.5 y 0.7.6").
    pub label: &'static str,
}

/// The packs Ocaso can check: 0.7.5 and 0.7.6 (pcsetup.rs:35 at v0.7.5 and v0.7.6), and 0.7.7 to
/// 0.8.1 (pcsetup.rs:32-37 at v0.8.1; 0.7.7's own launcher still pinned the old digest).
pub const PACKS: &[Pack] = &[
    Pack { first: [0, 7, 5], last: [0, 7, 6], sha256: "0fa6e8f72eff21e413135767c7817a0e5c7a4218c5299b8c17e45dd4eca0fbd5", with_077: false, label: "0.7.5 y 0.7.6" },
    Pack { first: [0, 7, 7], last: [0, 8, 1], sha256: SHADER_PACK_SHA256, with_077: true, label: "0.7.7 a 0.8.1" },
];

/// The pack of an installed release ("v0.8.1"), if Ocaso knows it.
pub fn pack_for(version: &str) -> Option<&'static Pack> {
    let v = crate::vodka_settings::version(version)?;
    PACKS.iter().find(|p| p.first <= v && v <= p.last)
}

/// The newest pack Ocaso knows.
pub fn current_pack() -> &'static Pack {
    PACKS.last().unwrap()
}

/// What the versions Ocaso can check come to, for the interface ("0.7.5 a 0.8.1").
pub const PACKS_LABEL: &str = "0.7.5 a 0.8.1";

impl Pack {
    /// Its files besides nvidia-od\.
    pub fn release(&self) -> Vec<&'static str> {
        RELEASE_SHADERS.iter().copied().filter(|n| self.with_077 || !ADDED_IN_077.contains(n)).collect()
    }
    /// Every file its fingerprint covers, sorted the way VODKA sorts them (byte order).
    pub fn names(&self) -> Vec<&'static str> {
        let mut v = self.release();
        v.push(SHADOW_OD);
        v.sort_unstable();
        v
    }
}
/// The official package and where VODKA publishes it (scripts/build-release.ps1:360, ports.rs).
const RELEASE_ZIP: &str = "vodka-win64.zip";
const RELEASE_BASE: &str = "https://github.com/skuza-oss/vodka/releases/download";

/// Replacements VODKA no longer ships; their stems are skipped by the runtime and left out of the
/// package. crates/larp-gpu/src/retired_shaders.rs:5-26.
const RETIRED: &[&str] = &[
    "adc5c689b0552cc2.mesh", "89a622617919c92a.mesh", "a6a6702e5c2a8ba9.mesh", "b7a81f5b96f4ca93.mesh",
    "64ea0f3428db6a24.pixel", "6539386abadf88c7.pixel", "43e24028d4a1faef.pixel", "43fc2af1f70920f1.pixel",
    "456f02b52910aabc.pixel", "2d0cace65bc05bb2.pixel", "e732a8b4bea4c0dd.vertex", "1d7b30217b395cd8.vertex",
    "23f70fe3863757dc.vertex", "25ebc92075b62822.vertex", "72c739b61097456d.vertex", "f841ad74ec6e7367.mesh",
    "5bd95fdec765c0d6.mesh", "6697dff15287e544.compute",
];

/// The stems whose binding sidecars the v0.7.1 updater skipped. pcsetup.rs:79-84, CHANGELOG 0.7.2/0.7.3.
/// Only the tests read it: they check that the release list carries all of them.
#[cfg(test)]
pub const PROMOTED: &[&str] = &["2dc364df5d3278b8.compute", "34fb51b8a0312e82.compute", "940c2635dc1312f4.compute", "f0c91b4d2578f5bf.compute"];
/// The sidecar kinds of a promoted shader (updater/install.rs, pcsetup/shaders.rs:44).
pub const SIDECARS: &[&str] = &["cbvs", "srvs", "tsrvs", "tuavs"];

/// What VODKA 0.8.0 and 0.8.1 ship in `shader-replace\` besides `nvidia-od\`: every
/// `shaders/replace/*.hlsl` as `.dxil` plus its `.views`/`.interface`/binding sidecars, minus
/// RETIRED (launcher/src-tauri/build.rs:5-48 and scripts/build-release.ps1:296-320). Generated from
/// the repository at the v0.8.1 tag; 0.7.5 and 0.7.6 had the same minus ADDED_IN_077.
pub const RELEASE_SHADERS: &[&str] = &[
    "002e93a6cc2aa355.compute.dxil",
    "002e93a6cc2aa355.compute.interface",
    "002e93a6cc2aa355.compute.views",
    "02737aba304c298a.compute.dxil",
    "02737aba304c298a.compute.views",
    "07c93bfb77fecebb.compute.dxil",
    "07c93bfb77fecebb.compute.interface",
    "07c93bfb77fecebb.compute.views",
    "07fb4c723c4241ed.compute.dxil",
    "0873f80dd84a3c5c.compute.dxil",
    "0873f80dd84a3c5c.compute.views",
    "08e50a381bf0a55d.compute.dxil",
    "08e50a381bf0a55d.compute.views",
    "0908c3a85098c08c.compute.dxil",
    "0aa7934094794dbf.compute.dxil",
    "0e64f14fae060d04.compute.dxil",
    "0e64f14fae060d04.compute.interface",
    "0e64f14fae060d04.compute.views",
    "0f9382de73901605.compute.dxil",
    "0f9382de73901605.compute.views",
    "0fa0a1fcb90a8d21.compute.dxil",
    "0fa0a1fcb90a8d21.compute.views",
    "1250dc0656b3c091.compute.dxil",
    "1250dc0656b3c091.compute.views",
    "136986812880cead.compute.dxil",
    "17829ac71aab4e8d.compute.dxil",
    "17829ac71aab4e8d.compute.views",
    "191ecaed66eea3b1.compute.dxil",
    "1aa247ed3653b616.compute.dxil",
    "1f1fbd86759b3da2.compute.dxil",
    "221925bf9ed4e06e.compute.dxil",
    "221925bf9ed4e06e.compute.views",
    "22f3f0f74693bff9.compute.dxil",
    "22f3f0f74693bff9.compute.views",
    "2561af9577c47289.compute.dxil",
    "2dc364df5d3278b8.compute.cbvs",
    "2dc364df5d3278b8.compute.dxil",
    "2dc364df5d3278b8.compute.srvs",
    "2dc364df5d3278b8.compute.tsrvs",
    "2dc364df5d3278b8.compute.tuavs",
    "306e8053bb5c7b83.compute.dxil",
    "306e8053bb5c7b83.compute.views",
    "32ed072b9f845048.compute.dxil",
    "32ed072b9f845048.compute.views",
    "34fb51b8a0312e82.compute.cbvs",
    "34fb51b8a0312e82.compute.dxil",
    "34fb51b8a0312e82.compute.srvs",
    "34fb51b8a0312e82.compute.tsrvs",
    "34fb51b8a0312e82.compute.tuavs",
    "3592426e3e9142d8.compute.dxil",
    "3592426e3e9142d8.compute.views",
    "36f04a4ed0ad1d9b.compute.dxil",
    "36f04a4ed0ad1d9b.compute.views",
    "381ef16494cc782d.compute.dxil",
    "381ef16494cc782d.compute.views",
    "3adb6fc86da11a5b.compute.dxil",
    "3adb6fc86da11a5b.compute.views",
    "3d121c93c7f9a057.compute.dxil",
    "3d121c93c7f9a057.compute.views",
    "41d9434155880e8a.compute.dxil",
    "41d9434155880e8a.compute.views",
    "43ce3255529b200a.compute.dxil",
    "43ce3255529b200a.compute.views",
    "47c46db387f30d7e.compute.dxil",
    "47c46db387f30d7e.compute.views",
    "4e816e1ef600ddcf.compute.dxil",
    "4e816e1ef600ddcf.compute.views",
    "51ada146938b49a2.compute.dxil",
    "51ada146938b49a2.compute.views",
    "534b3645dd344ab2.compute.dxil",
    "534b3645dd344ab2.compute.views",
    "559d9f0184e15fe3.compute.dxil",
    "559d9f0184e15fe3.compute.views",
    "5f13c9550dc4ab39.compute.dxil",
    "5f13c9550dc4ab39.compute.views",
    "645f920002a6a43f.compute.dxil",
    "645f920002a6a43f.compute.views",
    "6871d6e4b3ac9a10.compute.dxil",
    "693d1d787d4a22eb.compute.dxil",
    "693d1d787d4a22eb.compute.views",
    "6d7fe7745ab9c6d8.compute.dxil",
    "6d7fe7745ab9c6d8.compute.views",
    "6f225b641c5b0708.compute.dxil",
    "7c1419b5888b6d38.compute.dxil",
    "7c649c422f6208e4.pixel.dxil",
    "7ec122fc9eedf367.compute.dxil",
    "7ec122fc9eedf367.compute.views",
    "813783478ebb80e6.compute.dxil",
    "813783478ebb80e6.compute.views",
    "881646f629ed5b13.compute.dxil",
    "881646f629ed5b13.compute.views",
    "8e5d070d8d4793ea.compute.dxil",
    "8e5d070d8d4793ea.compute.views",
    "926c46bab3b86bd6.compute.dxil",
    "940c2635dc1312f4.compute.cbvs",
    "940c2635dc1312f4.compute.dxil",
    "940c2635dc1312f4.compute.srvs",
    "940c2635dc1312f4.compute.tsrvs",
    "940c2635dc1312f4.compute.tuavs",
    "96ccb14ef981fd85.compute.dxil",
    "96ccb14ef981fd85.compute.interface",
    "96ccb14ef981fd85.compute.views",
    "9701445db7a7e2f9.compute.dxil",
    "9701445db7a7e2f9.compute.views",
    "9ac4b1d124bf5473.compute.dxil",
    "9ac4b1d124bf5473.compute.views",
    "9ad3577822ed8af2.compute.dxil",
    "9ad3577822ed8af2.compute.views",
    "a10179ab7eda0dc3.compute.dxil",
    "a1b20bc47e3c9597.compute.dxil",
    "a1b20bc47e3c9597.compute.views",
    "a1bf269d5b19f025.compute.dxil",
    "a25ed0e3d4d521ba.compute.dxil",
    "a41f0b553a07e79d.compute.dxil",
    "a41f0b553a07e79d.compute.views",
    "a74a0746279f960d.compute.dxil",
    "a74a0746279f960d.compute.views",
    "a96bb7e19625fc8d.compute.dxil",
    "a96bb7e19625fc8d.compute.views",
    "aeb93e0888250bd3.compute.dxil",
    "aeb93e0888250bd3.compute.views",
    "afeea48bbb9913ad.compute.dxil",
    "afeea48bbb9913ad.compute.views",
    "b0f711280e298008.compute.dxil",
    "b0f711280e298008.compute.views",
    "b1317a69b11072be.compute.dxil",
    "b1e1f8b58b12a8bb.compute.dxil",
    "b1e1f8b58b12a8bb.compute.views",
    "b1eb5db361c10621.compute.dxil",
    "b58eb3ca6ee46427.compute.dxil",
    "b58eb3ca6ee46427.compute.views",
    "b8f3f7979d6bbc50.compute.dxil",
    "b96880482a17f632.compute.dxil",
    "be1e7049f0bd75d0.compute.dxil",
    "be1e7049f0bd75d0.compute.views",
    "be59cd593738e557.compute.dxil",
    "be59cd593738e557.compute.views",
    "c07823591d4c66c0.compute.dxil",
    "c2d3fdeffa839418.compute.dxil",
    "c2d3fdeffa839418.compute.views",
    "c3f65a5eb6b8cbb3.pixel.dxil",
    "c4183d3cbee28e8e.compute.dxil",
    "c44697c4f620d86e.compute.dxil",
    "c44697c4f620d86e.compute.views",
    "ca91c1392fd098a4.compute.dxil",
    "ca91c1392fd098a4.compute.views",
    "caf96a3229145fa6.compute.dxil",
    "caf96a3229145fa6.compute.views",
    "d3c330847c597f3c.compute.dxil",
    "d50c03da6d935d87.compute.dxil",
    "d50c03da6d935d87.compute.views",
    "d5f6125b52723fc9.compute.dxil",
    "d5f6125b52723fc9.compute.views",
    "d72397c79be4bd1a.compute.dxil",
    "dbdbf36298727135.compute.dxil",
    "dbdbf36298727135.compute.interface",
    "dbdbf36298727135.compute.views",
    "e4a9f58e3acfcf7b.compute.dxil",
    "e4a9f58e3acfcf7b.compute.interface",
    "e8c962358d862e3f.compute.dxil",
    "e8c962358d862e3f.compute.views",
    "e9c39e7efe3c508d.compute.dxil",
    "e9c39e7efe3c508d.compute.views",
    "eae3498e6553afa8.compute.dxil",
    "ecbdc68c0c21db6f.compute.dxil",
    "f0c91b4d2578f5bf.compute.cbvs",
    "f0c91b4d2578f5bf.compute.dxil",
    "f0c91b4d2578f5bf.compute.srvs",
    "f0c91b4d2578f5bf.compute.tsrvs",
    "f0c91b4d2578f5bf.compute.tuavs",
    "f22a76fcb967ee59.compute.dxil",
    "f22a76fcb967ee59.compute.views",
    "f607780aa8e502d0.compute.dxil",
    "f607780aa8e502d0.compute.views",
    "f656e96a62bb116b.compute.dxil",
    "f656e96a62bb116b.compute.views",
    "f76abe011ea678b3.compute.dxil",
    "f76abe011ea678b3.compute.views",
    "fb515ca95d694c18.compute.dxil",
    "fb515ca95d694c18.compute.views",
    "ffd9788ba9fec033.compute.dxil",
    "ffd9788ba9fec033.compute.views",
];

/// The grammar VODKA uses for shader-replace files: 16 hex digits, a stage, an extension.
/// launcher/src-tauri/src/pcsetup/shaders.rs:27-38.
fn grammar(name: &str) -> Option<(&str, &str)> {
    let mut parts = name.split('.');
    let hash = parts.next()?;
    let stage = parts.next()?;
    let ext = parts.next()?;
    if parts.next().is_some() || hash.len() != 16 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    if !matches!(stage, "compute" | "pixel" | "vertex" | "mesh") {
        return None;
    }
    Some((&name[..16 + 1 + stage.len()], ext))
}

fn shader_kind(ext: &str) -> bool {
    matches!(ext, "dxil" | "views" | "interface" | "cbvs" | "srvs" | "tsrvs" | "tuavs")
}

/// Every file the current pack's fingerprint covers, sorted the way VODKA sorts them (byte order).
#[cfg(test)]
pub fn pack_names() -> Vec<&'static str> {
    current_pack().names()
}

fn sha256_bytes(r: &mut impl Read) -> std::io::Result<([u8; 32], u64)> {
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut n = 0u64;
    loop {
        let k = r.read(&mut buf)?;
        if k == 0 {
            break;
        }
        n += k as u64;
        h.update(&buf[..k]);
    }
    Ok((h.finalize().into(), n))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// The pack's fingerprint as VODKA computes it: names in order, each file 1 byte to 16 MiB.
pub fn fingerprint(dir: &Path, names: &[&str]) -> Result<String, String> {
    let mut pack = Sha256::new();
    for &name in names {
        let mut f = File::open(dir.join(name)).map_err(|_| format!("falta {name}"))?;
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        if !(1..=16 * 1024 * 1024).contains(&len) {
            return Err(format!("{name} tiene un tamaño no válido"));
        }
        let (digest, read) = sha256_bytes(&mut f).map_err(|_| format!("no se pudo leer {name}"))?;
        if read != len {
            return Err(format!("{name} cambió mientras se leía"));
        }
        pack.update(name.as_bytes());
        pack.update([0u8]);
        pack.update(digest);
    }
    Ok(hex(&pack.finalize()))
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct PackAudit {
    pub dir: String,
    pub exists: bool,
    /// Files of the release found.
    pub found: usize,
    pub expected: usize,
    pub missing: Vec<String>,
    /// A binding sidecar whose .dxil is not there (pcsetup.rs:141-148).
    pub orphan_sidecars: Vec<String>,
    /// Shader files of another pack (Victory/ReVictory, LarpCity) mixed in, and their marker.
    pub foreign: Vec<String>,
    pub foreign_dxil: usize,
    pub victory_marker: bool,
    /// Replacements VODKA retired that are still there (the runtime skips them by name).
    pub retired: Vec<String>,
    /// The fingerprint, computed only when nothing is missing.
    pub fingerprint: Option<String>,
    /// "ok", "sin_carpeta", "ajenos", "incompleto", "distinto", "sin_verificar", "retirados"
    pub verdict: String,
    pub installed_version: String,
}

pub fn audit_pack(dir: &Path, installed_version: &str) -> PackAudit {
    // The pack of the installed release; for one Ocaso does not know, the newest (only a match
    // with a known fingerprint says "ok" then).
    let known = pack_for(installed_version);
    let pack = known.unwrap_or(current_pack());
    let mut a = PackAudit {
        dir: dir.to_string_lossy().into_owned(),
        exists: dir.is_dir(),
        expected: pack.release().len() + 1,
        installed_version: installed_version.to_string(),
        ..Default::default()
    };
    if !a.exists {
        a.verdict = "sin_carpeta".into();
        return a;
    }
    // Any known pack's file is VODKA's, not foreign (0.7.7's new shader beside a 0.7.6 pack).
    let release: BTreeSet<&str> = RELEASE_SHADERS.iter().copied().collect();
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_ascii_lowercase();
        if !e.path().is_file() {
            continue;
        }
        if name == ".shader-pack-version" {
            a.victory_marker = true;
            a.foreign.push(name);
            continue;
        }
        let Some((stem, ext)) = grammar(&name) else { continue };
        if !shader_kind(ext) || release.contains(name.as_str()) {
            continue;
        }
        if RETIRED.contains(&stem) {
            a.retired.push(name);
        } else {
            if ext == "dxil" {
                a.foreign_dxil += 1;
            }
            a.foreign.push(name);
        }
    }
    a.foreign.sort();
    a.retired.sort();
    let names = pack.names();
    for &name in &names {
        if dir.join(name).is_file() {
            a.found += 1;
        } else {
            a.missing.push(name.to_string());
        }
    }
    for name in pack.release() {
        if let Some((stem, ext)) = grammar(name) {
            if SIDECARS.contains(&ext) && dir.join(name).is_file() && !dir.join(format!("{stem}.dxil")).is_file() {
                a.orphan_sidecars.push(name.to_string());
            }
        }
    }
    a.verdict = if !a.foreign.is_empty() {
        "ajenos".into()
    } else if !a.missing.is_empty() {
        "incompleto".into()
    } else {
        match fingerprint(dir, &names) {
            Ok(f) => {
                let ok = f == pack.sha256;
                a.fingerprint = Some(f);
                if ok && !a.retired.is_empty() {
                    "retirados".into()
                } else if ok {
                    "ok".into()
                } else if known.is_some() {
                    "distinto".into()
                } else {
                    "sin_verificar".into()
                }
            }
            Err(_) => "distinto".into(),
        }
    };
    a
}

// ---------------------------------------------------------------------------------------------
// The cache: cache\shaders (CPU translations), cache\pipelines (PSO blobs and warm lists)
// ---------------------------------------------------------------------------------------------

/// The translation entry format of VODKA 0.7.2 to 0.7.5: crates/larp-gpu/src/shader_cache.rs:668-671.
/// Older entries (VSH1..VSH4) are ignored by it and translated again once; they are not damage.
pub const SHADER_FORMAT: &str = "VSH5";
/// An entry: magic, stage word, DXIL length word, ... then a 32-byte BLAKE3 digest (shader_cache.rs:718-850).
const VSH_MIN: u64 = 4 + 4 + 4 + 32;
/// A PSO blob: `VICBLOB1`, the payload's length (u64 LE), the first 16 bytes of its BLAKE3, the
/// payload. crates/larp-gpu/src/pipeline/blobs.rs:16-19, 329-350.
const BLOB_TAG: &[u8; 8] = b"VICBLOB1";
const BLOB_HEADER: u64 = 32;
/// The warm pipeline list: `VICMAN02`, a 32-byte identity, 32-byte records in increasing key order,
/// then the BLAKE3 of everything before it. crates/larp-gpu/src/pipeline/manifest.rs:25-31, 48-57.
const MANIFEST_PREFIX: &str = "warm-manifest-v2-";
const MANIFEST_MAGIC: &[u8; 8] = b"VICMAN02";
/// The lists of the title's creations (pipeline/created.rs:56-65).
const CREATED: [(&str, &[u8; 8]); 2] = [("created-pipelines.bin", b"VICPSOS1"), ("created-shaders.bin", b"VICPSHD1")];

#[derive(Serialize, Clone, Debug, Default)]
pub struct ShaderEntries {
    pub files: u64,
    pub bytes: u64,
    /// Entries read, by their format (VSH5, VSH4...). In a quick look only a sample is read.
    pub formats: BTreeMap<String, u64>,
    pub read: u64,
    /// Too short or not a VSH entry: VODKA translates them again.
    pub damaged: Vec<String>,
    /// `.tmp-*` files of an interrupted write (larp-pipeline/src/cache.rs:103-108).
    pub leftovers: u64,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct BlobEntries {
    pub files: u64,
    pub bytes: u64,
    /// Read and checked (header in a quick look; header and BLAKE3 in a full check).
    pub checked: u64,
    pub damaged: Vec<String>,
    /// `*.tmp` files of a write that did not finish (blobs.rs:1118).
    pub leftovers: u64,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct WarmList {
    pub name: String,
    pub records: u64,
    pub ok: bool,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct CacheReport {
    pub dir: String,
    pub exists: bool,
    pub deep: bool,
    pub shaders: ShaderEntries,
    pub blobs: BlobEntries,
    pub warm: Vec<WarmList>,
    /// Warm lists of the v1 format (0.5.5 to 0.6.x): VODKA 0.7.5 no longer reads them.
    pub old_warm: u64,
    pub created_ok: Vec<(String, bool)>,
    pub drawn_listed: Option<u64>,
    pub dstorage_bytes: u64,
    pub images_bytes: u64,
    pub total_bytes: u64,
    /// The translations are of the format the installed VODKA reads.
    pub reusable: bool,
}

fn dir_size(d: &Path) -> (u64, u64) {
    let mut files = 0;
    let mut bytes = 0;
    let mut stack = vec![d.to_path_buf()];
    while let Some(p) = stack.pop() {
        for e in fs::read_dir(&p).into_iter().flatten().flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                stack.push(e.path());
            } else {
                files += 1;
                bytes += e.metadata().map(|m| m.len()).unwrap_or(0);
            }
        }
    }
    (files, bytes)
}

fn is_hex(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The format tag of one translation entry, or None when it cannot be one.
pub fn vsh_format(bytes_head: &[u8], len: u64) -> Option<String> {
    if len < VSH_MIN || bytes_head.len() < 4 || &bytes_head[..3] != b"VSH" || !bytes_head[3].is_ascii_digit() {
        return None;
    }
    Some(String::from_utf8_lossy(&bytes_head[..4]).into_owned())
}

/// Whether a PSO blob file is whole: its header matches its size, and with `full`, its hash.
pub fn blob_ok(path: &Path, full: bool) -> bool {
    let Ok(mut f) = File::open(path) else { return false };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut head = [0u8; 32];
    if len <= BLOB_HEADER || f.read_exact(&mut head).is_err() || &head[..8] != BLOB_TAG {
        return false;
    }
    let want = u64::from_le_bytes(head[8..16].try_into().unwrap());
    if want != len - BLOB_HEADER {
        return false;
    }
    if !full {
        return true;
    }
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                h.update(&buf[..n]);
            }
            Err(_) => return false,
        }
    }
    h.finalize().as_bytes()[..16] == head[16..32]
}

/// A warm list is whole: magic, identity, whole records in increasing order, and its digest.
pub fn warm_list(bytes: &[u8]) -> Option<u64> {
    let head = 8 + 32;
    if bytes.len() < head + 32 || &bytes[..8] != MANIFEST_MAGIC || (bytes.len() - head - 32) % 32 != 0 {
        return None;
    }
    let (body, digest) = bytes.split_at(bytes.len() - 32);
    if blake3::hash(body).as_bytes() != digest {
        return None;
    }
    let records: Vec<&[u8]> = body[head..].chunks(32).collect();
    if records.windows(2).any(|w| w[0][..16] >= w[1][..16]) {
        return None;
    }
    Some(records.len() as u64)
}

/// Looks at the cache. A quick look reads a sample of translation entries and every blob's
/// header; `deep` reads every entry and hashes every blob. `progress(done, total)` while it reads.
pub fn cache_report(cache: &Path, deep: bool, progress: &dyn Fn(u64, u64)) -> CacheReport {
    let mut r = CacheReport { dir: cache.to_string_lossy().into_owned(), exists: cache.is_dir(), deep, ..Default::default() };
    if !r.exists {
        return r;
    }
    // The type and size of every entry come with the directory listing (DirEntry::metadata is
    // free on Windows; Path::is_file opens each file: ~250,000 of them in a big cache).
    // What the walks below see but do not count anywhere still goes into total_bytes, so the
    // cache is walked once: (bytes, it is a real file) of an entry, symlinks left out like dir_size.
    let kind = |e: &fs::DirEntry| e.metadata().ok().filter(|m| !m.file_type().is_symlink()).map(|m| (m.len(), m.is_dir()));
    let mut shaders_other = 0u64;
    let mut pipes_other = 0u64;
    // Translations: shaders\<2 hex>\<62 hex>.
    let mut entries: Vec<(PathBuf, u64)> = vec![];
    for sub in fs::read_dir(cache.join("shaders")).into_iter().flatten().flatten() {
        let sname = sub.file_name().to_string_lossy().into_owned();
        match kind(&sub) {
            // Only shaders\<2 hex>\ holds translations. VODKA 0.8's preparation journal
            // (shaders\prep-inflight\v1\..., its PSOSLOT/PSO-SET records and owner file) and
            // anything else beside them are its own bookkeeping, never damage.
            Some((_, true)) if sname.len() == 2 && is_hex(&sname) => {}
            Some((_, true)) => {
                shaders_other += dir_size(&sub.path()).1;
                continue;
            }
            // prep-crashes.log and the like.
            Some((len, false)) => {
                shaders_other += len;
                continue;
            }
            None => continue,
        }
        for e in fs::read_dir(sub.path()).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let len = match kind(&e) {
                Some((len, false)) => len,
                Some((_, true)) => {
                    shaders_other += dir_size(&e.path()).1;
                    continue;
                }
                None => continue,
            };
            r.shaders.files += 1;
            r.shaders.bytes += len;
            if name.starts_with(".tmp-") {
                r.shaders.leftovers += 1;
            } else if name.len() == 62 && is_hex(&name) {
                entries.push((e.path(), len));
            } else {
                r.shaders.damaged.push(format!("shaders/{sname}/{name}"));
            }
        }
    }
    // Blobs: pipelines\blobs*\<2 hex>\<rest>.
    let pipes = cache.join("pipelines");
    let mut blobs: Vec<PathBuf> = vec![];
    for d in fs::read_dir(&pipes).into_iter().flatten().flatten() {
        let dname = d.file_name().to_string_lossy().into_owned();
        match kind(&d) {
            Some((_, true)) if dname.starts_with("blobs") => {}
            Some((_, true)) => {
                pipes_other += dir_size(&d.path()).1;
                continue;
            }
            Some((len, false)) => {
                pipes_other += len;
                continue;
            }
            None => continue,
        }
        for sub in fs::read_dir(d.path()).into_iter().flatten().flatten() {
            match kind(&sub) {
                Some((_, true)) => {}
                Some((len, false)) => {
                    pipes_other += len;
                    continue;
                }
                None => continue,
            }
            for e in fs::read_dir(sub.path()).into_iter().flatten().flatten() {
                let len = match kind(&e) {
                    Some((len, false)) => len,
                    Some((_, true)) => {
                        pipes_other += dir_size(&e.path()).1;
                        continue;
                    }
                    None => continue,
                };
                r.blobs.files += 1;
                r.blobs.bytes += len;
                if e.file_name().to_string_lossy().ends_with(".tmp") {
                    r.blobs.leftovers += 1;
                } else {
                    blobs.push(e.path());
                }
            }
        }
    }
    // A quick look reads up to 2000 of each, spread over the whole cache; `deep` reads them all.
    let spread = |n: usize| -> (usize, usize) {
        let take = if deep { n } else { n.min(2000) };
        (take, if take == 0 { 1 } else { (n / take).max(1) })
    };
    let (sample, step) = spread(entries.len());
    let (blob_sample, blob_step) = spread(blobs.len());
    let total = (sample + blob_sample) as u64;
    let mut done = 0u64;
    let rel = |p: &Path| p.strip_prefix(cache).map(|x| x.to_string_lossy().replace('\\', "/")).unwrap_or_default();
    for (p, len) in entries.iter().step_by(step).take(sample) {
        let mut head = [0u8; 4];
        let fmt = File::open(p).ok().and_then(|mut f| f.read_exact(&mut head).ok()).and_then(|_| vsh_format(&head, *len));
        r.shaders.read += 1;
        match fmt {
            Some(f) => *r.shaders.formats.entry(f).or_default() += 1,
            None => r.shaders.damaged.push(rel(p)),
        }
        done += 1;
        if done % 512 == 0 {
            progress(done, total);
        }
    }
    for p in blobs.iter().step_by(blob_step).take(blob_sample) {
        r.blobs.checked += 1;
        if !blob_ok(p, deep) {
            r.blobs.damaged.push(rel(p));
        }
        done += 1;
        if done % 512 == 0 {
            progress(done, total);
        }
    }
    progress(total, total);
    for e in fs::read_dir(&pipes).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with(MANIFEST_PREFIX) && name.ends_with(".bin") {
            let bytes = fs::read(e.path()).unwrap_or_default();
            let records = warm_list(&bytes);
            r.warm.push(WarmList { name, records: records.unwrap_or(0), ok: records.is_some() });
        } else if name.starts_with("warm-manifest-v1") {
            r.old_warm += 1;
        }
    }
    r.warm.sort_by(|a, b| a.name.cmp(&b.name));
    for (name, tag) in CREATED {
        let p = pipes.join(name);
        if p.is_file() {
            let mut head = [0u8; 8];
            let ok = File::open(&p).and_then(|mut f| f.read_exact(&mut head)).is_ok() && &head == tag;
            r.created_ok.push((name.to_string(), ok));
        }
    }
    r.drawn_listed = fs::read_to_string(pipes.join("drawn-pipelines.txt")).ok().map(|t| t.lines().filter(|l| !l.trim().is_empty()).count() as u64);
    r.dstorage_bytes = dir_size(&cache.join("dstorage")).1;
    r.images_bytes = dir_size(&cache.join("images")).1;
    // The total without walking the cache a second time: what was counted above, the rest apart.
    for e in fs::read_dir(cache).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_lowercase();
        r.total_bytes += match kind(&e) {
            Some((_, true)) if name == "shaders" => r.shaders.bytes + shaders_other,
            Some((_, true)) if name == "pipelines" => r.blobs.bytes + pipes_other,
            Some((_, true)) if name == "dstorage" => r.dstorage_bytes,
            Some((_, true)) if name == "images" => r.images_bytes,
            Some((_, true)) => dir_size(&e.path()).1,
            Some((len, false)) => len,
            None => 0,
        };
    }
    r.reusable = r.shaders.formats.get(SHADER_FORMAT).copied().unwrap_or(0) > 0;
    r.shaders.damaged.truncate(200);
    r.blobs.damaged.truncate(200);
    r
}

// ---------------------------------------------------------------------------------------------
// Repair of shader-replace from the official package of the installed version
// ---------------------------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug, Default)]
pub struct RepairResult {
    /// Files put back or replaced with the package's verified copy.
    pub replaced: Vec<String>,
    /// Foreign or retired files moved out of shader-replace (never deleted).
    pub moved: Vec<String>,
    /// Where the old copies were kept.
    pub kept_in: String,
}

/// Takes the package's `shader-replace\` files out of `zip` into `stage` by their own release
/// names only (a path in the archive never decides where a file is written), and checks the
/// result against the fingerprint VODKA pins for `pack`.
pub fn stage_from_zip(zip: &Path, stage: &Path, pack: &Pack) -> Res<()> {
    let f = File::open(zip).map_err(err("abrir el paquete de VODKA"))?;
    let mut z = zip::ZipArchive::new(f).map_err(err("leer el paquete de VODKA"))?;
    let wanted: BTreeSet<&str> = pack.names().into_iter().collect();
    let mut got = BTreeSet::new();
    // What the package may unpack in all: VODKA's own updater caps the whole zip at 256 MiB
    // (launcher updater.rs:77-78); shader-replace is a small part of it.
    let mut written: u64 = 0;
    for i in 0..z.len() {
        let mut e = z.by_index(i).map_err(err("leer el paquete de VODKA"))?;
        if e.is_dir() {
            continue;
        }
        let raw = e.name().replace('\\', "/");
        // "<top>/shader-replace/<name>" or "shader-replace/<name>", nothing else.
        let rest = match raw.split_once("shader-replace/") {
            Some((top, rest)) if top.is_empty() || (top.ends_with('/') && !top[..top.len() - 1].contains('/') && !top.contains("..")) => rest,
            _ => continue,
        };
        let lower = rest.to_ascii_lowercase();
        let Some(&name) = wanted.get(lower.as_str()) else { continue };
        if e.size() > 16 * 1024 * 1024 || !got.insert(name) {
            return Err(format!("el paquete trae {name} repetido o demasiado grande: no lo uso"));
        }
        let out = stage.join(name);
        fs::create_dir_all(out.parent().unwrap()).map_err(err("preparar la carpeta temporal"))?;
        let mut w = File::create(&out).map_err(err("descomprimir"))?;
        written += std::io::copy(&mut (&mut e).take(16 * 1024 * 1024 + 1), &mut w).map_err(err("descomprimir"))?;
        if written > 256 * 1024 * 1024 {
            return Err("el paquete descomprime más de lo que puede ser shader-replace: no lo uso".into());
        }
    }
    if got.len() != wanted.len() {
        return Err(format!("al paquete le faltan {} archivos de shader-replace: no es el oficial completo", wanted.len() - got.len()));
    }
    let f = fingerprint(stage, &pack.names())?;
    if f != pack.sha256 {
        return Err(format!("los shaders del paquete no coinciden con la huella que publica VODKA {}: no los uso", pack.label));
    }
    Ok(())
}

fn same_file(a: &Path, b: &Path) -> bool {
    let h = |p: &Path| File::open(p).ok().and_then(|mut f| sha256_bytes(&mut f).ok()).map(|x| x.0);
    match (h(a), h(b)) {
        (Some(x), Some(y)) => x == y,
        _ => false,
    }
}

/// Puts the verified copies from `stage` in place of what is missing or different in `dir`, and
/// moves foreign and retired files out. All or nothing: the old files are kept in `kept` and put
/// back if any step fails, and the result must match the fingerprint.
pub fn apply_stage(dir: &Path, stage: &Path, kept: &Path, pack: &Pack) -> Res<RepairResult> {
    let tag = format!("v{}.{}.{}", pack.last[0], pack.last[1], pack.last[2]);
    let audit = audit_pack(dir, &tag);
    let mut todo: Vec<&str> = vec![];
    for name in pack.names() {
        let cur = dir.join(name);
        if !cur.is_file() || !same_file(&cur, &stage.join(name)) {
            todo.push(name);
        }
    }
    let out_of_pack: Vec<String> = audit.foreign.iter().chain(audit.retired.iter()).cloned().collect();
    let mut res = RepairResult { kept_in: kept.to_string_lossy().into_owned(), ..Default::default() };
    if todo.is_empty() && out_of_pack.is_empty() {
        return Ok(res);
    }
    fs::create_dir_all(kept).map_err(err("crear la carpeta de copias"))?;
    // Journal of what moved, to undo it.
    let mut moved_old: Vec<String> = vec![];
    let mut placed: Vec<String> = vec![];
    let result = (|| -> Res<()> {
        for name in &out_of_pack {
            let to = kept.join(name);
            fs::rename(dir.join(name), &to).map_err(err("apartar un shader ajeno"))?;
            moved_old.push(name.clone());
        }
        for &name in &todo {
            let to = dir.join(name);
            fs::create_dir_all(to.parent().unwrap()).map_err(err("crear la carpeta"))?;
            let part = to.with_extension("ocaso-part");
            fs::copy(stage.join(name), &part).map_err(err("copiar un shader"))?;
            if to.exists() {
                let backup = kept.join(name);
                fs::create_dir_all(backup.parent().unwrap()).map_err(err("crear la carpeta de copias"))?;
                fs::rename(&to, &backup).map_err(err("apartar el shader anterior"))?;
                moved_old.push(name.to_string());
            }
            fs::rename(&part, &to).map_err(err("colocar un shader"))?;
            placed.push(name.to_string());
        }
        let f = fingerprint(dir, &pack.names())?;
        if f != pack.sha256 {
            return Err("tras reparar, shader-replace sigue sin coincidir con la huella de VODKA".into());
        }
        Ok(())
    })();
    if let Err(e) = result {
        for name in &placed {
            let _ = fs::remove_file(dir.join(name));
        }
        for name in &moved_old {
            let _ = fs::rename(kept.join(name), dir.join(name));
        }
        for name in &todo {
            let _ = fs::remove_file(dir.join(name).with_extension("ocaso-part"));
        }
        return Err(format!("{e}. Se ha dejado shader-replace como estaba."));
    }
    res.replaced = todo.iter().map(|s| s.to_string()).collect();
    res.moved = out_of_pack;
    Ok(res)
}

fn download_zip(tag: &str, dest: &Path) -> Res<()> {
    let ok_tag = tag.len() <= 20 && tag.starts_with('v') && tag[1..].split('.').count() == 3 && tag[1..].split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    if !ok_tag {
        return Err(format!("no sé qué versión de VODKA tienes ({tag}): elige el {RELEASE_ZIP} a mano"));
    }
    let url = format!("{RELEASE_BASE}/{tag}/{RELEASE_ZIP}");
    let mut resp = reqwest::blocking::Client::builder()
        .user_agent(concat!("Ocaso/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .build()
        .map_err(err("preparar la descarga"))?
        .get(url)
        .send()
        .map_err(err("descargar el paquete de VODKA"))?
        .error_for_status()
        .map_err(err("descargar el paquete de VODKA"))?;
    const MAX: u64 = 256 * 1024 * 1024;
    if resp.content_length().unwrap_or(0) > MAX {
        return Err("el paquete es demasiado grande para ser el de VODKA: no lo descargo".into());
    }
    let mut f = File::create(dest).map_err(err("guardar la descarga"))?;
    let mut buf = vec![0u8; 1 << 20];
    let mut done = 0u64;
    loop {
        let n = resp.read(&mut buf).map_err(err("descargar"))?;
        if n == 0 {
            break;
        }
        done += n as u64;
        if done > MAX {
            return Err("el paquete es demasiado grande para ser el de VODKA: descarga descartada".into());
        }
        f.write_all(&buf[..n]).map_err(err("guardar la descarga"))?;
    }
    Ok(())
}

/// Repairs `shader-replace\` from the official package: a zip the player picked, or the one of
/// the installed version downloaded from VODKA's releases. Only a pack whose fingerprint Ocaso
/// knows (PACKS) is accepted, so another version cannot be repaired this way (Ocaso says so).
pub fn repair(paths: &Paths, installed_version: &str, zip: Option<&Path>) -> Res<RepairResult> {
    if !paths.vodka {
        return Err("esto es para VODKA".into());
    }
    crate::util::ensure_no_port_running("reparar shader-replace")?;
    let known = pack_for(installed_version);
    if zip.is_none() && known.is_none() {
        return Err(format!(
            "Ocaso solo conoce la huella del paquete de VODKA {PACKS_LABEL} y tienes {}: no puede comprobar otro paquete. Actualiza VODKA o vuelve a instalarlo",
            if installed_version.is_empty() { "una versión desconocida" } else { installed_version }
        ));
    }
    let pack = known.unwrap_or(current_pack());
    let work = std::env::temp_dir().join(format!("ocaso-shader-replace-{}", stamp()));
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).map_err(err("crear una carpeta temporal"))?;
    let result = (|| {
        let zip_path = match zip {
            Some(z) => z.to_path_buf(),
            None => {
                let z = work.join(RELEASE_ZIP);
                download_zip(installed_version, &z)?;
                z
            }
        };
        let stage = work.join("stage");
        fs::create_dir_all(&stage).map_err(err("crear una carpeta temporal"))?;
        stage_from_zip(&zip_path, &stage, pack)?;
        let kept = paths.enhanced().join("shader-replace-apartados").join(stamp());
        apply_stage(&paths.root.join("shader-replace"), &stage, &kept, pack)
    })();
    let _ = fs::remove_dir_all(&work);
    result
}

// ---------------------------------------------------------------------------------------------
// Shader preparation: vodka.exe prepare-shaders
// ---------------------------------------------------------------------------------------------

/// apps/larp/src/main.rs:181-195 and launcher/src-tauri/src/process/plan.rs:5-11: Fast passes no
/// flag (translations only), Balanced `--prepare-mode balanced`, Full `--pipelines`.
pub fn mode_args(mode: &str) -> Res<&'static [&'static str]> {
    match mode {
        "fast" => Ok(&[]),
        "balanced" => Ok(&["--prepare-mode", "balanced"]),
        "full" => Ok(&["--pipelines"]),
        _ => Err(format!("{mode} no es un modo de preparación de VODKA (fast, balanced o full)")),
    }
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Skipped {
    pub count: u64,
    pub reason: String,
    pub examples: String,
}

/// What the preparation said so far. Fields follow the lines of apps/larp/src/translate/prepare.rs.
#[derive(Serialize, Clone, Debug, Default)]
pub struct PrepState {
    pub mode: String,
    /// "PROGRESS done/total" (prepare.rs:302-310): every container, skipped ones included.
    pub done: u64,
    pub total: u64,
    /// "containers   scanning for shaders (files scanned: F, unique shaders: U, processed: P)".
    pub scanning: bool,
    pub files: u64,
    pub unique: u64,
    /// "COMPILE_LIMIT commit|ram N": fewer compile workers for lack of memory.
    pub limit: Option<(String, u64)>,
    /// The final "prepared" line (prepare.rs:578-583).
    pub summary: bool,
    pub prepared: u64,
    pub cached: u64,
    pub translated: u64,
    pub pipelines: u64,
    pub skipped: u64,
    pub skipped_reasons: Vec<Skipped>,
    pub wall_ms: Option<u64>,
    pub cache_dir: String,
    /// stderr "Shader preparation: N ..." (prepare.rs:556-596).
    pub cache_errors: u64,
    pub failed_pipelines: u64,
    pub unsupported_mesh: u64,
    pub malformed: bool,
    /// The vodka.exe in use does not know prepare-shaders or the mode (process/plan.rs:31-38).
    pub old_runtime: bool,
    /// It does not take `--console` (VODKA older than 0.8.0).
    pub no_console: bool,
    pub elapsed_ms: u64,
    /// The last line VODKA printed, for the screen.
    pub last_line: String,
}

fn num(s: &str) -> Option<u64> {
    let s = s.trim();
    (!s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten()
}

impl PrepState {
    pub fn observe(&mut self, source: &str, line: &str) {
        let text = line.trim();
        if text.is_empty() {
            return;
        }
        let lower = text.to_ascii_lowercase();
        if lower.contains("unexpected argument") && lower.contains("'--console'") {
            // A vodka.exe older than 0.8.0: prepare() runs it again without --console.
            self.no_console = true;
            return;
        }
        if (lower.contains("--prepare-mode") && lower.contains("unexpected argument"))
            || (lower.contains("prepare-shaders") && (lower.contains("unrecognized subcommand") || lower.contains("unexpected argument") || lower.contains("unknown subcommand")))
        {
            self.old_runtime = true;
        }
        if let Some(rest) = text.strip_prefix("PROGRESS ") {
            if let Some((d, t)) = rest.split_whitespace().next().and_then(|x| x.split_once('/')) {
                if let (Some(d), Some(t)) = (num(d), num(t)) {
                    if t > 0 {
                        self.total = t;
                        self.done = d.min(t);
                        self.scanning = false;
                    }
                }
            }
            return;
        }
        if let Some(rest) = text.strip_prefix("COMPILE_LIMIT ") {
            let mut it = rest.split_whitespace();
            match (it.next(), it.next().and_then(num)) {
                (Some("none"), _) => self.limit = None,
                (Some(k @ ("commit" | "ram")), Some(n)) => self.limit = Some((k.to_string(), n)),
                _ => {}
            }
            return;
        }
        self.last_line = text.chars().take(300).collect();
        if let Some(rest) = text.strip_prefix("containers") {
            let rest = rest.trim();
            if let Some(inner) = rest.strip_prefix("scanning for shaders (files scanned: ").and_then(|r| r.strip_suffix(')')) {
                self.scanning = true;
                if let Some((f, r2)) = inner.split_once(", unique shaders: ") {
                    if let Some((u, _p)) = r2.split_once(", processed: ") {
                        self.files = num(f).unwrap_or(self.files);
                        self.unique = num(u).unwrap_or(self.unique);
                    }
                }
            } else if rest == "scanning for shaders" {
                self.scanning = true;
            }
            return;
        }
        if let Some(rest) = text.strip_prefix("cache_dir") {
            self.cache_dir = rest.trim().to_string();
            return;
        }
        if let Some(rest) = text.strip_prefix("timing") {
            self.wall_ms = rest.split_whitespace().find_map(|kv| kv.strip_prefix("wall_ms=")).and_then(num);
            return;
        }
        if let Some(rest) = text.strip_prefix("skipped") {
            let rest = rest.trim();
            if let Some((count, why)) = rest.split_once(" x ") {
                if let Some(n) = num(count) {
                    let (reason, examples) = match why.rfind(" (") {
                        Some(i) if why.ends_with(')') => (why[..i].to_string(), why[i + 2..why.len() - 1].to_string()),
                        _ => (why.to_string(), String::new()),
                    };
                    self.skipped_reasons.push(Skipped { count: n, reason, examples });
                }
            }
            return;
        }
        if source == "stdout" || text.starts_with("prepared ") {
            if let Some(rest) = text.strip_prefix("prepared") {
                let report = rest.trim();
                if report == "0/0 shaders (no shader containers found)" {
                    self.summary = true;
                    return;
                }
                match parse_summary(report) {
                    Some((p, t, c, n, pipes, s)) => {
                        self.summary = true;
                        self.prepared = p;
                        self.total = t;
                        self.done = t;
                        self.cached = c;
                        self.translated = n;
                        self.pipelines = pipes;
                        self.skipped = s;
                        self.limit = None;
                    }
                    None => self.malformed = true,
                }
                return;
            }
        }
        if let Some(rest) = text.strip_prefix("Shader preparation: ") {
            if let Some((count, msg)) = rest.split_once(' ') {
                if let Some(n) = num(count).filter(|n| *n > 0) {
                    if msg == "shader cache errors." {
                        self.cache_errors = n;
                    } else if msg == "mesh pipeline checks unsupported on this device." {
                        self.unsupported_mesh = n;
                    } else if msg.starts_with("pipeline checks failed.") {
                        self.failed_pipelines = n;
                    }
                }
            }
        }
    }

    /// The outcome, as an id the interface explains: (finished well, id).
    pub fn outcome(&self, code: Option<i32>, cancelled: bool) -> (bool, &'static str) {
        if cancelled {
            return (false, "cancelado");
        }
        if self.old_runtime {
            return (false, "version_antigua");
        }
        if self.cache_errors > 0 {
            return (false, "errores_cache");
        }
        if !self.summary {
            return (false, if code == Some(0) { "sin_resumen" } else { "fallo" });
        }
        if self.malformed {
            return (false, "resumen_raro");
        }
        if self.total == 0 {
            return (false, "sin_shaders");
        }
        if self.prepared == 0 {
            return (false, "nada_traducido");
        }
        if self.failed_pipelines > 0 {
            return (false, "pipelines_fallidos");
        }
        if self.skipped > 0 {
            return (true, "con_saltados");
        }
        if self.mode == "fast" {
            return (true, "rapido_hecho");
        }
        if self.unsupported_mesh > 0 {
            return (true, "mesh_no_soportado");
        }
        if self.pipelines == 0 {
            return (false, "sin_pipelines");
        }
        (code == Some(0), if code == Some(0) { "hecho" } else { "fallo" })
    }
}

/// "a/b shaders (c cached, d newly translated, e pipelines, f skipped)", whose a + f must be b.
fn parse_summary(report: &str) -> Option<(u64, u64, u64, u64, u64, u64)> {
    let (counts, rest) = report.split_once(" shaders (")?;
    let (p, t) = counts.split_once('/')?;
    let (c, rest) = rest.split_once(" cached, ")?;
    let (n, rest) = rest.split_once(" newly translated, ")?;
    let (pipes, rest) = rest.split_once(" pipelines, ")?;
    let s = rest.strip_suffix(" skipped)")?;
    let (p, t, c, n, pipes, s) = (num(p)?, num(t)?, num(c)?, num(n)?, num(pipes)?, num(s)?);
    (p.checked_add(s)? == t).then_some((p, t, c, n, pipes, s))
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct PrepResult {
    pub ok: bool,
    pub outcome: String,
    pub exit_code: Option<i32>,
    pub state: PrepState,
    pub log: String,
}

static PREP_RUNNING: AtomicBool = AtomicBool::new(false);
static PREP_CANCEL: AtomicBool = AtomicBool::new(false);
static PREP_PID: Mutex<Option<u32>> = Mutex::new(None);

pub fn prep_running() -> bool {
    PREP_RUNNING.load(Ordering::SeqCst)
}

pub fn cancel_prep() -> bool {
    if !prep_running() {
        return false;
    }
    PREP_CANCEL.store(true, Ordering::SeqCst);
    true
}

/// The environment of VODKA's preparation (process/environment.rs:149-213): logging, the game,
/// the cache, shader-replace and the data folder. Balanced also takes Play's own switches so the
/// pipelines it warms are the ones Play draws (CHANGELOG 0.7.0: same settings for both), which is
/// what `play_env` brings.
pub fn prep_env(paths: &Paths, game_dir: &Path, mode: &str, play_env: Option<Vec<(String, String)>>) -> Vec<(String, String)> {
    let s = |p: &Path| p.to_string_lossy().into_owned();
    // Play-only switches VODKA never gives the preparation: key bindings and overlay theme
    // (environment.rs:216-264) and the per-run XeSS FG and rain fix (environment.rs:312-330, :440-444).
    const PLAY_ONLY: &[&str] = &["LARP_MNK_BINDINGS", "LARP_OVERLAY_THEME", "LARP_XESS_FG", "LARP_RAIN_FIX"];
    let mut env: Vec<(String, String)> = match (mode, play_env) {
        ("balanced", Some(v)) => v.into_iter().filter(|(k, _)| !PLAY_ONLY.contains(&k.as_str())).collect(),
        _ => vec![],
    };
    let mut set = |k: &str, v: String| {
        env.retain(|(x, _)| x != k);
        env.push((k.to_string(), v));
    };
    set("LARP_LOG", "info".into());
    set("NO_COLOR", "1".into());
    set("LARP_GAME_DIR", s(game_dir));
    set("LARP_CACHE_DIR", s(&paths.cache()));
    set("LARP_SHADER_REPLACE", s(&paths.root.join("shader-replace")));
    set("LARP_DATA_DIR", s(&paths.data_dir(crate::util::Profile::Main)));
    env
}

/// Runs `vodka.exe prepare-shaders <game> [mode]` in VODKA's folder and reports each change of
/// its progress. Returns when it ends (or is cancelled with [`cancel_prep`]).
/// `console`: "series-s" or "series-x", passed as `--console` like VODKA 0.8's launcher does
/// (CHANGELOG.md:20 at v0.8.1); a vodka.exe that does not take it (older than 0.8.0) is run
/// again without it.
pub fn prepare(paths: &Paths, mode: &str, env: Vec<(String, String)>, game_dir: &Path, console: Option<&str>, report: impl Fn(&PrepState)) -> Res<PrepResult> {
    if !paths.vodka {
        return Err("la preparación de shaders es de VODKA".into());
    }
    let args = mode_args(mode)?;
    crate::util::ensure_no_port_running("preparar los shaders")?;
    if PREP_RUNNING.swap(true, Ordering::SeqCst) {
        return Err("ya se están preparando los shaders".into());
    }
    PREP_CANCEL.store(false, Ordering::SeqCst);
    struct Done;
    impl Drop for Done {
        fn drop(&mut self) {
            PREP_RUNNING.store(false, Ordering::SeqCst);
            *PREP_PID.lock().unwrap() = None;
        }
    }
    let _done = Done;
    fs::create_dir_all(paths.cache().join("shaders")).map_err(err("crear la carpeta de la caché"))?;
    fs::create_dir_all(paths.logs()).map_err(err("crear logs"))?;
    let log_path = paths.logs().join("prepare-shaders.log");
    let mut log = File::create(&log_path).map_err(err("crear logs\\prepare-shaders.log"))?;
    let console = console.filter(|c| matches!(*c, "series-s" | "series-x"));
    let mut with_console = console.is_some();
    let started = std::time::Instant::now();
    let (st, exit, cancelled) = loop {
        let mut cmd = hidden_command(paths.larp_exe());
        for (k, _) in std::env::vars_os() {
            let ks = k.to_string_lossy().to_ascii_uppercase();
            if ks.starts_with("LARP_") || ks.starts_with("VODKA_") {
                cmd.env_remove(&k);
            }
        }
        for (k, v) in &env {
            cmd.env(k, v);
        }
        cmd.arg("prepare-shaders").arg(game_dir).args(args);
        let console_args: Vec<&str> = match console {
            Some(c) if with_console => vec!["--console", c],
            _ => vec![],
        };
        cmd.args(&console_args).current_dir(&paths.root);
        cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
        let mut child = cmd.spawn().map_err(err("arrancar vodka.exe prepare-shaders"))?;
        *PREP_PID.lock().unwrap() = Some(child.id());
        let (tx, rx) = std::sync::mpsc::channel::<(&'static str, String)>();
        for (source, stream) in [("stdout", child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>)), ("stderr", child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>))] {
            let Some(stream) = stream else { continue };
            let tx = tx.clone();
            std::thread::spawn(move || {
                let mut r = BufReader::new(stream);
                let mut buf = vec![];
                loop {
                    buf.clear();
                    match (&mut r).take(16 * 1024).read_until(b'\n', &mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            let text = String::from_utf8_lossy(&buf).trim_end_matches(['\r', '\n']).to_string();
                            if tx.send((source, text)).is_err() {
                                break;
                            }
                        }
                    }
                }
            });
        }
        drop(tx);
        let mut st = PrepState { mode: mode.to_string(), ..Default::default() };
        let _ = writeln!(log, "[ocaso] vodka.exe prepare-shaders {} {} {}", game_dir.display(), args.join(" "), console_args.join(" "));
        let mut last_report = std::time::Instant::now() - std::time::Duration::from_secs(1);
        let mut cancelled = false;
        let mut exit: Option<std::process::ExitStatus> = None;
        loop {
            match rx.recv_timeout(std::time::Duration::from_millis(200)) {
                Ok((source, text)) => {
                    let _ = writeln!(log, "[{source}] {text}");
                    st.observe(source, &text);
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    if exit.is_none() {
                        exit = child.wait().ok();
                    }
                    break;
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            }
            if PREP_CANCEL.load(Ordering::SeqCst) && !cancelled {
                cancelled = true;
                let _ = child.kill();
            }
            if exit.is_none() {
                if let Ok(Some(s)) = child.try_wait() {
                    exit = Some(s);
                }
            }
            st.elapsed_ms = started.elapsed().as_millis() as u64;
            if last_report.elapsed() >= std::time::Duration::from_millis(250) {
                report(&st);
                last_report = std::time::Instant::now();
            }
        }
        if st.no_console && with_console && !cancelled {
            let _ = writeln!(log, "[ocaso] this vodka.exe does not take --console: running it again without it");
            with_console = false;
            continue;
        }
        break (st, exit, cancelled);
    };
    let mut st = st;
    let code = exit.and_then(|s| s.code());
    st.elapsed_ms = started.elapsed().as_millis() as u64;
    let (ok, outcome) = st.outcome(code, cancelled);
    let _ = writeln!(log, "[ocaso] exit {code:?}, {outcome}");
    report(&st);
    Ok(PrepResult { ok, outcome: outcome.into(), exit_code: code, state: st, log: log_path.to_string_lossy().into_owned() })
}

// ---------------------------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------------------------

#[derive(Serialize)]
pub struct ShaderStatus {
    pub vodka: bool,
    pub version: String,
    pub pack_version: String,
    pub pack: PackAudit,
    pub cache: CacheReport,
    pub preparing: bool,
    pub game_running: bool,
}

fn installed_version(state: &tauri::State<'_, crate::AppState>) -> String {
    let cfg = state.cfg.lock().unwrap();
    cfg.ports.iter().find(|q| q.id == cfg.active_port && q.kind == "vodka").map(|q| q.version.clone()).unwrap_or_default()
}

#[tauri::command]
pub async fn vodka_shader_status(app: tauri::AppHandle, state: tauri::State<'_, crate::AppState>, deep: bool) -> Res<ShaderStatus> {
    use tauri::Emitter;
    let p = crate::paths(&state)?;
    let version = installed_version(&state);
    crate::blocking(move || {
        // VODKA's formats only: a LarpCity cache is not read here.
        let pack = if p.vodka { audit_pack(&p.root.join("shader-replace"), &version) } else { PackAudit::default() };
        let cache = if p.vodka {
            cache_report(&p.cache(), deep, &|done, total| {
                let _ = app.emit("shader-check", (done, total));
            })
        } else {
            CacheReport::default()
        };
        Ok(ShaderStatus {
            vodka: p.vodka,
            // The releases whose fingerprint applies here, for the page's texts.
            pack_version: if pack_for(&version).is_some() { version.trim_start_matches('v').to_string() } else { PACKS_LABEL.into() },
            version,
            pack,
            cache,
            preparing: prep_running(),
            game_running: crate::util::any_port_running().is_some(),
        })
    })
    .await
}

#[tauri::command]
pub async fn vodka_shader_prepare(app: tauri::AppHandle, state: tauri::State<'_, crate::AppState>, mode: String) -> Res<PrepResult> {
    use tauri::Emitter;
    let p = crate::paths(&state)?;
    mode_args(&mode)?;
    let game_dir = p.game_dir()?;
    if !game_dir.join(crate::util::TITLE_EXE).is_file() {
        return Err(format!("no encuentro el juego en {}: dile a Ocaso dónde está en «ports», «configurar»", game_dir.display()));
    }
    // Balanced warms what Play draws: it takes Play's own environment.
    let play_env = if mode == "balanced" { Some(crate::launch_plan(state.clone(), "main".into()).await?.env) } else { None };
    let env = prep_env(&p, &game_dir, &mode, play_env);
    let console = if state.cfg.lock().unwrap().console == "s" { "series-s" } else { "series-x" };
    crate::blocking(move || prepare(&p, &mode, env, &game_dir, Some(console), |s| { let _ = app.emit("shader-prep", s); })).await
}

#[tauri::command]
pub fn vodka_shader_cancel() -> bool {
    cancel_prep()
}

#[tauri::command]
pub async fn vodka_shader_repair(state: tauri::State<'_, crate::AppState>, zip: Option<String>) -> Res<RepairResult> {
    let p = crate::paths(&state)?;
    let version = installed_version(&state);
    crate::blocking(move || repair(&p, &version, zip.as_deref().map(Path::new))).await
}

// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ocaso-shaders-{name}-{}-{}", std::process::id(), stamp()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// A fake pack: each release file holds its own name, so the pinned fingerprint never matches
    /// (which is right: these are not VODKA's bytes).
    fn fake_pack(dir: &Path) {
        for name in pack_names() {
            let p = dir.join(name);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, name.as_bytes()).unwrap();
        }
    }

    #[test]
    fn release_list_is_well_formed() {
        assert_eq!(RELEASE_SHADERS.len(), 182);
        let mut sorted = RELEASE_SHADERS.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), RELEASE_SHADERS.len(), "sorted and without duplicates");
        for n in RELEASE_SHADERS {
            let (stem, ext) = grammar(n).unwrap_or_else(|| panic!("{n}"));
            assert!(shader_kind(ext) && !RETIRED.contains(&stem), "{n}");
        }
        for stem in PROMOTED {
            for ext in SIDECARS {
                assert!(RELEASE_SHADERS.contains(&format!("{stem}.{ext}").as_str()), "{stem}.{ext}");
            }
        }
        assert_eq!(SHADER_PACK_SHA256.len(), 64);
        assert!(*pack_names().last().unwrap() == SHADOW_OD, "nvidia-od sorts after the hex names");
    }

    #[test]
    fn each_vodka_has_its_own_pack() {
        assert_eq!(pack_for("v0.7.5").unwrap().release().len(), 181);
        assert_eq!(pack_for("v0.7.6"), pack_for("v0.7.5"));
        assert_eq!(pack_for("v0.7.7").unwrap().release().len(), 182);
        assert_eq!(pack_for("v0.8.1").unwrap().sha256, SHADER_PACK_SHA256);
        assert_eq!(pack_for(PACK_VERSION), Some(current_pack()));
        assert_eq!((pack_for("v0.7.4"), pack_for("v0.9.0"), pack_for("")), (None, None, None));
        assert!(!pack_for("v0.7.5").unwrap().names().contains(&ADDED_IN_077[0]));
        for p in PACKS {
            assert_eq!(p.sha256.len(), 64);
            assert!(p.first <= p.last);
        }
        // A 0.7.6 pack with 0.7.7's new shader beside it: not foreign, nothing missing.
        let d = tmp("packs");
        for name in pack_for("v0.7.6").unwrap().names() {
            let f = d.join(name);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(f, name.as_bytes()).unwrap();
        }
        let a = audit_pack(&d, "v0.7.6");
        assert_eq!((a.verdict.as_str(), a.expected), ("distinto", 182));
        fs::write(d.join(ADDED_IN_077[0]), b"x").unwrap();
        assert_eq!(audit_pack(&d, "v0.7.6").verdict, "distinto");
        // The same folder for 0.8.1 is complete too; an unknown release cannot be verified.
        assert_eq!(audit_pack(&d, "v0.8.1").verdict, "distinto");
        assert_eq!(audit_pack(&d, "v0.9.0").verdict, "sin_verificar");
        fs::remove_file(d.join(ADDED_IN_077[0])).unwrap();
        let a = audit_pack(&d, "v0.8.1");
        assert_eq!((a.verdict.as_str(), a.missing.as_slice()), ("incompleto", &[ADDED_IN_077[0].to_string()][..]));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn fingerprint_binds_names_bytes_and_every_member() {
        let d = tmp("fp");
        fake_pack(&d);
        let names = pack_names();
        let a = fingerprint(&d, &names).unwrap();
        fs::write(d.join(names[3]), b"changed").unwrap();
        assert_ne!(fingerprint(&d, &names).unwrap(), a);
        fs::write(d.join(names[3]), b"").unwrap();
        assert!(fingerprint(&d, &names).is_err(), "an empty file is not a shader");
        fs::remove_file(d.join(names[3])).unwrap();
        assert!(fingerprint(&d, &names).unwrap_err().contains(names[3]));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn incomplete_shader_replace_is_found_and_named() {
        let d = tmp("audit");
        assert_eq!(audit_pack(&d.join("nope"), PACK_VERSION).verdict, "sin_carpeta");
        fake_pack(&d);
        // Every file there but not VODKA's bytes: on 0.7.5 that is "distinto", elsewhere unverifiable.
        assert_eq!(audit_pack(&d, PACK_VERSION).verdict, "distinto");
        assert_eq!(audit_pack(&d, "v0.6.0").verdict, "sin_verificar");
        // The v0.7.1 updater's gap: a promoted shader without its sidecar.
        let side = "2dc364df5d3278b8.compute.tuavs";
        fs::remove_file(d.join(side)).unwrap();
        let a = audit_pack(&d, PACK_VERSION);
        assert_eq!(a.verdict, "incompleto");
        assert_eq!(a.missing, [side]);
        assert_eq!(a.found, a.expected - 1);
        // A sidecar left without its shader.
        fs::write(d.join(side), b"x").unwrap();
        fs::remove_file(d.join("2dc364df5d3278b8.compute.dxil")).unwrap();
        let a = audit_pack(&d, PACK_VERSION);
        assert_eq!(a.orphan_sidecars.len(), 4, "{:?}", a.orphan_sidecars);
        fs::write(d.join("2dc364df5d3278b8.compute.dxil"), b"x").unwrap();
        // A foreign pack mixed in, and a retired replacement.
        fs::write(d.join(".shader-pack-version"), b"1").unwrap();
        fs::write(d.join("0123456789abcdef.compute.dxil"), b"foreign").unwrap();
        fs::write(d.join("6697dff15287e544.compute.dxil"), b"retired").unwrap();
        fs::write(d.join("readme.txt"), b"not a shader").unwrap();
        let a = audit_pack(&d, PACK_VERSION);
        assert_eq!(a.verdict, "ajenos");
        assert!(a.victory_marker && a.foreign_dxil == 1);
        assert_eq!(a.foreign, [".shader-pack-version", "0123456789abcdef.compute.dxil"]);
        assert_eq!(a.retired, ["6697dff15287e544.compute.dxil"]);
        let _ = fs::remove_dir_all(&d);
    }

    fn zip_of(dir: &Path, out: &Path, extra: &[(&str, &[u8])]) {
        let f = File::create(out).unwrap();
        let mut z = zip::ZipWriter::new(f);
        let o: zip::write::SimpleFileOptions = Default::default();
        for name in pack_names() {
            z.start_file(format!("vodka-win64/shader-replace/{name}"), o).unwrap();
            z.write_all(&fs::read(dir.join(name)).unwrap()).unwrap();
        }
        for (n, b) in extra {
            z.start_file(*n, o).unwrap();
            z.write_all(b).unwrap();
        }
        z.finish().unwrap();
    }

    #[test]
    fn a_package_that_does_not_match_the_pinned_fingerprint_is_refused() {
        let d = tmp("zip");
        let src = d.join("src");
        fake_pack(&src);
        let zip = d.join("vodka-win64.zip");
        // A zip-slip attempt and an unrelated file: neither may be written anywhere.
        zip_of(&src, &zip, &[("vodka-win64/shader-replace/../../evil.dll", b"x"), ("../shader-replace/x.dll", b"x"), ("vodka-win64/vodka.exe", b"x")]);
        let stage = d.join("stage");
        fs::create_dir_all(&stage).unwrap();
        let e = stage_from_zip(&zip, &stage, current_pack()).unwrap_err();
        assert!(e.contains("huella"), "{e}");
        assert!(!d.join("evil.dll").exists() && !stage.join("evil.dll").exists() && !stage.join("vodka.exe").exists());
        // An incomplete package is refused before any hashing.
        let partial = d.join("partial.zip");
        fs::remove_file(src.join(RELEASE_SHADERS[0])).unwrap();
        let f = File::create(&partial).unwrap();
        let mut z = zip::ZipWriter::new(f);
        for name in pack_names().into_iter().filter(|n| *n != RELEASE_SHADERS[0]) {
            z.start_file(format!("vodka-win64/shader-replace/{name}"), zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(&fs::read(src.join(name)).unwrap()).unwrap();
        }
        z.finish().unwrap();
        let stage2 = d.join("stage2");
        fs::create_dir_all(&stage2).unwrap();
        assert!(stage_from_zip(&partial, &stage2, current_pack()).unwrap_err().contains("faltan 1"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_failed_repair_leaves_shader_replace_as_it_was() {
        let d = tmp("apply");
        let dir = d.join("shader-replace");
        let stage = d.join("stage");
        fake_pack(&dir);
        fake_pack(&stage);
        fs::remove_file(dir.join("2dc364df5d3278b8.compute.cbvs")).unwrap();
        fs::write(dir.join("002e93a6cc2aa355.compute.dxil"), b"damaged").unwrap();
        fs::write(dir.join("0123456789abcdef.compute.dxil"), b"foreign").unwrap();
        let before: Vec<(String, Vec<u8>)> = fs::read_dir(&dir).unwrap().flatten().filter(|e| e.path().is_file()).map(|e| (e.file_name().to_string_lossy().into_owned(), fs::read(e.path()).unwrap())).collect();
        // The fake stage is not VODKA's pack, so the final check fails and everything goes back.
        let e = apply_stage(&dir, &stage, &d.join("kept"), current_pack()).unwrap_err();
        assert!(e.contains("como estaba"), "{e}");
        for (name, bytes) in &before {
            assert_eq!(&fs::read(dir.join(name)).unwrap(), bytes, "{name}");
        }
        assert!(!dir.join("2dc364df5d3278b8.compute.cbvs").exists(), "nothing half-repaired stays");
        assert!(fs::read_dir(&dir).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().ends_with("ocaso-part")));
        let _ = fs::remove_dir_all(&d);
    }

    fn write_blob(path: &Path, payload: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut b = BLOB_TAG.to_vec();
        b.extend((payload.len() as u64).to_le_bytes());
        b.extend(&blake3::hash(payload).as_bytes()[..16]);
        b.extend(payload);
        fs::write(path, b).unwrap();
    }

    fn manifest(records: &[[u8; 32]]) -> Vec<u8> {
        let mut b = MANIFEST_MAGIC.to_vec();
        b.extend([7u8; 32]);
        for r in records {
            b.extend(r);
        }
        let d = blake3::hash(&b);
        b.extend(d.as_bytes());
        b
    }

    #[test]
    fn damaged_cache_entries_are_found_and_nothing_is_deleted() {
        let d = tmp("cache");
        let cache = d.join("cache");
        let vsh = |magic: &[u8], len: usize| {
            let mut v = magic.to_vec();
            v.resize(len, 0);
            v
        };
        let sh = cache.join("shaders").join("ab");
        fs::create_dir_all(&sh).unwrap();
        let name = |c: char| std::iter::repeat(c).take(62).collect::<String>();
        fs::write(sh.join(name('1')), vsh(b"VSH5", 200)).unwrap();
        fs::write(sh.join(name('2')), vsh(b"VSH5", 200)).unwrap();
        fs::write(sh.join(name('3')), vsh(b"VSH4", 200)).unwrap();
        fs::write(sh.join(name('4')), vsh(b"VSH5", 10)).unwrap(); // truncated
        fs::write(sh.join(name('5')), vsh(b"XXXX", 200)).unwrap(); // not an entry
        fs::write(sh.join(".tmp-12-0"), b"half").unwrap();
        let blobs = cache.join("pipelines").join("blobs").join("cd");
        write_blob(&blobs.join("e".repeat(30)), b"pipeline bytes");
        write_blob(&blobs.join("f".repeat(30)), b"other pipeline");
        let mut bad = fs::read(blobs.join("f".repeat(30))).unwrap();
        *bad.last_mut().unwrap() ^= 1; // same size, wrong hash: only the full check sees it
        fs::write(blobs.join("f".repeat(30)), bad).unwrap();
        fs::write(blobs.join("a".repeat(30)), b"VICBLOB1short").unwrap();
        fs::write(blobs.join(format!("{}.12.0.tmp", "b".repeat(30))), b"x").unwrap();
        let pipes = cache.join("pipelines");
        let mut r1 = [1u8; 32];
        r1[0] = 1;
        let mut r2 = [2u8; 32];
        r2[0] = 2;
        fs::write(pipes.join("warm-manifest-v2-aa.bin"), manifest(&[r1, r2])).unwrap();
        let mut broken = manifest(&[r1, r2]);
        broken[50] ^= 1;
        fs::write(pipes.join("warm-manifest-v2-bb.bin"), broken).unwrap();
        fs::write(pipes.join("warm-manifest-v2-cc.bin"), manifest(&[r2, r1])).unwrap(); // out of order
        fs::write(pipes.join("warm-manifest-v1.bin"), b"old").unwrap();
        fs::write(pipes.join("created-pipelines.bin"), b"VICPSOS1....").unwrap();
        fs::write(pipes.join("created-shaders.bin"), b"WRONGTAG....").unwrap();
        fs::write(pipes.join("drawn-pipelines.txt"), "a\nb\n\nc\n").unwrap();
        // VODKA 0.8's preparation journal and crash log: its bookkeeping, not damaged entries.
        let journal = cache.join("shaders").join("prep-inflight").join("v1");
        fs::create_dir_all(&journal).unwrap();
        fs::write(journal.join("owner"), b"1234").unwrap();
        fs::write(journal.join("0001.rec"), b"PSOSLOT1....").unwrap();
        fs::write(journal.join("0002.rec"), b"PSO-SET1....").unwrap();
        fs::write(cache.join("shaders").join("prep-crashes.log"), b"crash at 12\n").unwrap();
        let files_before = crate::util::count_files(&cache);

        let quick = cache_report(&cache, false, &|_, _| {});
        assert_eq!(quick.shaders.files, 6);
        assert_eq!(quick.shaders.leftovers, 1);
        assert_eq!(quick.shaders.formats.get("VSH5"), Some(&2));
        assert_eq!(quick.shaders.formats.get("VSH4"), Some(&1));
        assert_eq!(quick.shaders.damaged.len(), 2);
        assert!(quick.reusable);
        assert_eq!(quick.blobs.files, 4);
        assert_eq!(quick.blobs.leftovers, 1);
        assert_eq!(quick.blobs.damaged.len(), 1, "the header check catches the short one");
        let deep = cache_report(&cache, true, &|_, _| {});
        assert_eq!(deep.blobs.damaged.len(), 2, "the hash check catches the flipped byte");
        assert_eq!(deep.warm.iter().map(|w| (w.name.as_str(), w.ok, w.records)).collect::<Vec<_>>(), [("warm-manifest-v2-aa.bin", true, 2), ("warm-manifest-v2-bb.bin", false, 0), ("warm-manifest-v2-cc.bin", false, 0)]);
        assert_eq!(deep.old_warm, 1);
        assert_eq!(deep.created_ok, [("created-pipelines.bin".to_string(), true), ("created-shaders.bin".to_string(), false)]);
        assert_eq!(deep.drawn_listed, Some(3));
        assert_eq!(crate::util::count_files(&cache), files_before, "looking never removes a file");
        // the total, counted in the same walk, is what walking the whole cache gives
        fs::create_dir_all(cache.join("dstorage").join("x")).unwrap();
        fs::write(cache.join("dstorage").join("x").join("d.bin"), b"dstorage!").unwrap();
        fs::create_dir_all(cache.join("images")).unwrap();
        fs::write(cache.join("images").join("i.bin"), b"img").unwrap();
        fs::create_dir_all(cache.join("other").join("deeper")).unwrap();
        fs::write(cache.join("other").join("deeper").join("o.bin"), b"other bytes").unwrap();
        fs::write(cache.join("loose.txt"), b"loose").unwrap();
        fs::write(cache.join("shaders").join("loose"), b"in shaders").unwrap();
        fs::create_dir_all(sh.join("nested")).unwrap();
        fs::write(sh.join("nested").join("n"), b"nested").unwrap();
        fs::write(cache.join("pipelines").join("blobs").join("stray"), b"stray").unwrap();
        fs::create_dir_all(blobs.join("deep")).unwrap();
        fs::write(blobs.join("deep").join("z"), b"zz").unwrap();
        fs::create_dir_all(cache.join("pipelines").join("misc")).unwrap();
        fs::write(cache.join("pipelines").join("misc").join("m"), b"misc").unwrap();
        let again = cache_report(&cache, false, &|_, _| {});
        assert_eq!(again.total_bytes, dir_size(&cache).1);
        assert_eq!((again.shaders.files, again.blobs.files), (6, 4), "only entries where they belong are counted");
        assert_eq!((again.dstorage_bytes, again.images_bytes), (9, 3));
        let _ = fs::remove_dir_all(&d);
    }

    /// Downloads VODKA 0.8.0's official package and checks that the release list and the
    /// fingerprint Ocaso computes match the SHA-256 VODKA pins. Needs internet; nothing is installed.
    #[test]
    #[ignore]
    fn real_vodka_075_package_matches_the_pinned_fingerprint() {
        let work = tmp("real");
        let zip = work.join(RELEASE_ZIP);
        download_zip(PACK_VERSION, &zip).unwrap();
        let stage = work.join("stage");
        fs::create_dir_all(&stage).unwrap();
        stage_from_zip(&zip, &stage, current_pack()).unwrap();
        assert_eq!(audit_pack(&stage, PACK_VERSION).verdict, "ok");
        let _ = fs::remove_dir_all(&work);
    }

    #[test]
    fn mode_arguments_are_vodkas() {
        assert!(mode_args("fast").unwrap().is_empty());
        assert_eq!(mode_args("balanced").unwrap(), ["--prepare-mode", "balanced"]);
        assert_eq!(mode_args("full").unwrap(), ["--pipelines"]);
        assert!(mode_args("full; del").is_err());
    }

    /// The lines of a real Balanced run, in the shape prepare.rs prints them.
    #[test]
    fn preparation_output_is_followed() {
        let mut s = PrepState { mode: "balanced".into(), ..Default::default() };
        for (src, l) in [
            ("stdout", r"cache_dir    D:\VODKA\cache\shaders"),
            ("stdout", "host         wave32=true view_heap_limit=1000000 view_title_limit=999000"),
            ("stdout", "containers   scanning for shaders"),
            ("stdout", "containers   scanning for shaders (files scanned: 1200, unique shaders: 9000, processed: 640)"),
            ("stdout", "COMPILE_LIMIT commit 2"),
            ("stdout", "PROGRESS 640/25689"),
        ] {
            s.observe(src, l);
        }
        assert!(!s.scanning);
        assert_eq!((s.files, s.unique, s.done, s.total), (1200, 9000, 640, 25689));
        assert_eq!(s.limit, Some(("commit".into(), 2)));
        s.observe("stdout", "COMPILE_LIMIT none 0");
        assert_eq!(s.limit, None);
        for (src, l) in [
            ("stderr", "Shader preparation: 3 pipeline checks failed. These pipelines may need to compile during play."),
            ("stdout", "timing       wall_ms=412345 scan_ms=1 dedup_ms=2 enqueue_ms=3 shader_worker_ms=4 pipeline_worker_ms=5 workers=12 mode=Balanced history_ms=6"),
            ("stdout", "prepared     25680/25689 shaders (25000 cached, 680 newly translated, 4021 pipelines, 9 skipped)"),
            ("stdout", "skipped      7 x unsupported opcode v_mad_u## (0a1b2c3d4e5f6a7b, 1b2c3d4e5f6a7b8c, ...)"),
            ("stdout", "skipped      2 x bad shader (ffeeddccbbaa9988)"),
        ] {
            s.observe(src, l);
        }
        assert!(s.summary);
        assert_eq!((s.prepared, s.total, s.cached, s.translated, s.pipelines, s.skipped), (25680, 25689, 25000, 680, 4021, 9));
        assert_eq!(s.wall_ms, Some(412345));
        assert_eq!(s.skipped_reasons.len(), 2);
        assert_eq!(s.skipped_reasons[0].count, 7);
        assert_eq!(s.skipped_reasons[0].reason, "unsupported opcode v_mad_u##");
        assert_eq!(s.failed_pipelines, 3);
        assert_eq!(s.outcome(Some(0), false), (false, "pipelines_fallidos"));
        s.failed_pipelines = 0;
        assert_eq!(s.outcome(Some(0), false), (true, "con_saltados"));
        assert_eq!(s.outcome(Some(0), true), (false, "cancelado"));
        // A summary whose numbers do not add up is not believed.
        let mut bad = PrepState::default();
        bad.observe("stdout", "prepared     5/10 shaders (1 cached, 4 newly translated, 0 pipelines, 1 skipped)");
        assert!(bad.malformed && !bad.summary);
        // No containers at all, or an old vodka.exe without prepare-shaders.
        let mut none = PrepState::default();
        none.observe("stdout", "prepared     0/0 shaders (no shader containers found)");
        assert_eq!(none.outcome(Some(0), false), (false, "sin_shaders"));
        let mut old = PrepState::default();
        old.observe("stderr", "error: unrecognized subcommand 'prepare-shaders'");
        assert_eq!(old.outcome(Some(2), false), (false, "version_antigua"));
        // A vodka.exe before 0.8.0 refusing --console: not "too old", prepare() runs it again.
        let mut no_console = PrepState::default();
        no_console.observe("stderr", "error: unexpected argument '--console' found");
        no_console.observe("stderr", "Usage: vodka.exe prepare-shaders <GAME_DIR>");
        assert!(no_console.no_console && !no_console.old_runtime);
        let mut fast = PrepState { mode: "fast".into(), ..Default::default() };
        fast.observe("stdout", "prepared     100/100 shaders (40 cached, 60 newly translated, 0 pipelines, 0 skipped)");
        assert_eq!(fast.outcome(Some(0), false), (true, "rapido_hecho"));
        let mut cache_err = fast.clone();
        cache_err.observe("stderr", "Shader preparation: 2 shader cache errors.");
        assert_eq!(cache_err.outcome(Some(1), false), (false, "errores_cache"));
    }

    #[test]
    fn preparation_environment_matches_vodkas() {
        let root = tmp("env");
        fs::write(root.join("vodka.exe"), b"").unwrap();
        fs::create_dir_all(root.join("shader-replace")).unwrap();
        let p = Paths::new(&root.to_string_lossy()).unwrap();
        let game = Path::new(r"D:\Juego");
        let env = prep_env(&p, game, "full", Some(vec![("LARP_RT".into(), "hardware".into())]));
        let keys: Vec<&str> = env.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["LARP_LOG", "NO_COLOR", "LARP_GAME_DIR", "LARP_CACHE_DIR", "LARP_SHADER_REPLACE", "LARP_DATA_DIR"], "full ignores Play's switches");
        let env = prep_env(&p, game, "balanced", Some(vec![("LARP_RT".into(), "hardware".into()), ("LARP_LOG".into(), "debug".into())]));
        assert!(env.contains(&("LARP_RT".into(), "hardware".into())), "balanced keeps Play's switches");
        assert!(env.contains(&("LARP_LOG".into(), "info".into())) && !env.contains(&("LARP_LOG".into(), "debug".into())));
        let _ = fs::remove_dir_all(&root);
    }
}
