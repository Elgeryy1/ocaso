//! VODKA's runtime components ("Get Runtimes" in its own launcher), managed one by one from Ocaso.
//!
//! The catalog (addresses, versions, folders and SHA-256 pins) is VODKA 0.7.5's
//! (launcher/src-tauri/src/runtimes.rs:86-375). Nothing is taken from VODKA's repository itself:
//! every file comes from its publisher (Microsoft, SDL, NVIDIA, AMD, Intel) or, for the two files
//! VODKA mirrors itself, from `skuza-oss/vodka-runtimes` and the openNR package VODKA pins.
//! Left out on purpose: MFG-Unlocker (third party, patches Streamline) and the DLSS INT8
//! accelerator (third party, loads as a renamed `version.dll` and brings its own frame generation).
//!
//! Every change is a transaction: download into a temporary folder, check each file against its
//! pin (and its Authenticode signer when VODKA says NVIDIA signs it), copy beside the target, and
//! only then swap. A failure at any step leaves the folder exactly as it was. The files a change
//! replaces or removes are kept in `enhanced\runtimes-anterior\<id>` so "restaurar" can put them back.

use crate::util::{err, hidden_command, Res};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// The biggest download accepted, but for the Neural Rendering archive (runtimes.rs:16).
const MAX_DOWNLOAD: u64 = 512 * 1024 * 1024;
/// The biggest single file accepted, but for the Neural Rendering model (runtimes.rs:17).
const MAX_MEMBER: u64 = 192 * 1024 * 1024;
/// The pinned Neural Rendering archive and its model are larger (runtimes.rs:20-21).
const NR_ARCHIVE_SIZE: u64 = 745_405_590;
const NR_MAX_MEMBER: u64 = 276_162_560;

/// The Authenticode signer VODKA requires of NVIDIA's files (larp-gpu dlss/nr/runtime.rs:19).
pub const NVIDIA_SIGNER: &str = "NVIDIA Corporation";

pub struct Member {
    /// Where it goes, under the component's folder.
    pub name: &'static str,
    /// Its path inside the archive ("" for a single-file download).
    inside: &'static str,
    sha256: &'static str,
}

pub enum Source {
    /// One archive; its own pin when its publisher gives a fixed one.
    Archive { url: &'static str, pin: Option<&'static str> },
    /// Single files under a fixed address of their publisher.
    Files { base: &'static str },
}

/// What a component needs from the graphics card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Needs {
    Any,
    /// An NVIDIA GeForce RTX of one of these generations (20, 30, 40, 50) and, when given, a
    /// driver at least this version (610.88 as 61088).
    Rtx { from: u32, to: u32, driver: Option<u32> },
}

/// How the file's origin is vouched for, beyond its SHA-256 pin.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Trust {
    /// The pin alone (VODKA states no signer for these files).
    Pin,
    /// The pin, and these members' Authenticode signature must be valid (any signer).
    Signed,
    /// The pin, and these members must be signed by NVIDIA Corporation.
    Nvidia,
    /// Not signed by NVIDIA: a community build trusted only by its pin (openNR).
    UnsignedPinned,
}

pub struct Component {
    pub id: &'static str,
    pub title: &'static str,
    pub version: &'static str,
    /// Under VODKA's folder ("" for beside vodka.exe).
    pub folder: &'static str,
    source: Source,
    members: &'static [Member],
    /// Installed with VODKA: the game needs it (or its default path uses it) to start.
    pub default: bool,
    pub needs: Needs,
    pub trust: Trust,
    /// The members the signature check applies to (all when empty).
    signed: &'static [&'static str],
    /// Where VODKA 0.7.5 lists it.
    pub source_ref: &'static str,
}

/// For `launch`, `setup`, `system` and `ports`, which call `crate::vodka::missing`.
pub type Package = Component;

const fn m(name: &'static str, inside: &'static str, sha256: &'static str) -> Member {
    Member { name, inside, sha256 }
}

const DLSS_BASE: &str = "https://github.com/NVIDIA/DLSS/raw/9981c6350dc58c0ce21f024fd65e31e851c31689/lib/Windows_x86_64/rel";
/// The openNR package both Neural Rendering backends are taken from (runtimes.rs:24-27).
const NR_ARCHIVE: Source = Source::Archive {
    url: "https://github.com/ShyVortex/dlss-unlocked/releases/download/NR-v0.10.11/dlss-unlocked-standalone-NR-v0.10.11.zip",
    pin: Some("ccdaeed76f8a1cf4247909b11635b79aa23a727012a7baf867c8b4796f7488e4"),
};
/// The driver the Neural Rendering runtime asks for (larp-gpu dlss/nr/runtime.rs:27-29).
pub const NR_MIN_DRIVER: u32 = 61088;

pub const CATALOG: &[Component] = &[
    Component {
        id: "agility",
        title: "Direct3D 12 Agility SDK",
        version: "1.620.2",
        folder: "D3D12",
        source: Source::Archive { url: "https://api.nuget.org/v3-flatcontainer/microsoft.direct3d.d3d12/1.620.2/microsoft.direct3d.d3d12.1.620.2.nupkg", pin: None },
        members: &[
            m("D3D12Core.dll", "build/native/bin/x64/D3D12Core.dll", "70a6d47d335b4a15180544c01a35b84474522a369dc582d85fe057313a3aeaa0"),
            m("LICENSE.txt", "LICENSE.txt", "c30b054818f141f016901bbb6260069bed3bdb0ee30bbad52f389258ec1a50af"),
        ],
        default: true,
        needs: Needs::Any,
        trust: Trust::Pin,
        signed: &[],
        source_ref: "runtimes.rs:87-108",
    },
    Component {
        id: "sdl",
        title: "SDL3",
        version: "3.4.20",
        folder: "",
        source: Source::Archive { url: "https://github.com/libsdl-org/SDL/releases/download/release-3.4.20/SDL3-3.4.20-win32-x64.zip", pin: None },
        // 0.7.5 keeps SDL's license as sdl3-license.txt: VODKA's own LICENSE.txt lives beside vodka.exe.
        members: &[
            m("SDL3.dll", "SDL3.dll", "66844f10251cc1c10619ed5d8e4e3224f564900ee6d69ba87d63de782addae40"),
            m("sdl3-license.txt", "LICENSE.txt", "1c040b8271b37e5076359f8fd54240e371114112924d2df81ef87c7d6a1dfdfd"),
        ],
        default: true,
        needs: Needs::Any,
        trust: Trust::Pin,
        signed: &[],
        source_ref: "runtimes.rs:109-130",
    },
    Component {
        id: "dlss",
        title: "NVIDIA DLSS",
        version: "310.9.16",
        folder: "dlss",
        source: Source::Files { base: DLSS_BASE },
        members: &[m("nvngx_dlss.dll", "", "d00b5b0ab29c3ca101b70c3a5ecb3a01b7ef33766a3383a28a18623083e6123e")],
        default: true,
        needs: Needs::Rtx { from: 20, to: 50, driver: None },
        trust: Trust::Pin,
        signed: &[],
        source_ref: "runtimes.rs:131-144",
    },
    Component {
        id: "dlss-rr",
        title: "NVIDIA DLSS Ray Reconstruction",
        version: "310.9.16",
        folder: "dlss",
        source: Source::Files { base: DLSS_BASE },
        members: &[m("nvngx_dlssd.dll", "", "b49435ae346f227feafe7bbe937d88277ea0ee7323975ec06488f377fdb46cee")],
        default: false,
        needs: Needs::Rtx { from: 20, to: 50, driver: None },
        trust: Trust::Pin,
        signed: &[],
        source_ref: "runtimes.rs:145-158",
    },
    Component {
        id: "dlss-latewarp",
        title: "NVIDIA Reflex 2 Frame Warp",
        version: "310.7",
        folder: "dlss",
        source: Source::Files { base: "https://github.com/skuza-oss/vodka-runtimes/releases/download/latewarp-310.7" },
        members: &[m("nvngx_latewarp.dll", "", "4cd075c1602458f731480db39c8c84965fb15c36e77c5ecc3304a6c199a893d2")],
        default: false,
        needs: Needs::Rtx { from: 20, to: 50, driver: None },
        // CHANGELOG.md:8, "NVIDIA Authenticode-signed nvngx_latewarp.dll 310.7.0.0".
        trust: Trust::Nvidia,
        signed: &[],
        source_ref: "runtimes.rs:159-172",
    },
    Component {
        id: "dlss-nr",
        title: "DLSS 5 Neural Rendering (RTX 50)",
        version: "310.9.16",
        folder: "dlss",
        source: NR_ARCHIVE,
        members: &[m("nvngx_dlssnr.dll", "OptiScaler/streamline/nvngx_dlssnr.dll", "2bc19bc09a7b89dd44f73e2ac0108fcc586e2154bdd0830f242f4f040e28789f")],
        default: false,
        needs: Needs::Rtx { from: 50, to: 50, driver: Some(NR_MIN_DRIVER) },
        // larp-gpu dlss/nr/runtime.rs:19 and :293: refused unless signed by NVIDIA Corporation.
        trust: Trust::Nvidia,
        signed: &[],
        source_ref: "runtimes.rs:175-187",
    },
    Component {
        id: "dlss-nr-compat",
        title: "DLSS 5 Neural Rendering (RTX 20/30/40, openNR)",
        version: "310.9.16.0",
        folder: "dlss-nr-compat",
        source: NR_ARCHIVE,
        members: &[m("nvngx_dlssnr.dll", "nvngx_dlssnr.dll", "cdfa6c1ec784867182164c7836f324f087b5c9f374d0c9fe46f54999feabf3ed")],
        default: false,
        needs: Needs::Rtx { from: 20, to: 40, driver: Some(NR_MIN_DRIVER) },
        trust: Trust::UnsignedPinned,
        signed: &[],
        source_ref: "runtimes.rs:188-200",
    },
    Component {
        id: "fsr",
        title: "AMD FidelityFX (FSR)",
        version: "2.4.0",
        folder: "fsr",
        source: Source::Files { base: "https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/raw/7539ae8b6568ad29ed78a753404351daf3b5cca7/Kits/FidelityFX/signedbin" },
        members: &[
            m("amd_fidelityfx_loader_dx12.dll", "", "e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb"),
            m("amd_fidelityfx_upscaler_dx12.dll", "", "aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace"),
            m("amd_fidelityfx_framegeneration_dx12.dll", "", "e6843252f58b0341a0d80f6a20bc0d840643ee95bc48c22cac08745344577bb6"),
        ],
        default: true,
        needs: Needs::Any,
        trust: Trust::Pin,
        signed: &[],
        source_ref: "runtimes.rs:259-284",
    },
    Component {
        id: "xess",
        title: "Intel XeSS",
        version: "3.0.2",
        folder: "xess",
        source: Source::Archive { url: "https://github.com/intel/xess/releases/download/v3.0.2/XeSS_SDK_3.0.2.zip", pin: Some("88b8a373f30e33f3558a77a93e634f11b8132fc3047ea1a8edeead32b8471990") },
        members: &[
            m("libxess.dll", "bin/libxess.dll", "251659dd84a3e84de67c886a4186e01f3eca49b00641906fe38bb6b807e5d5b7"),
            m("libxess_fg.dll", "bin/libxess_fg.dll", "ec5e0c65e075570c6ede72618bb666d0be0c2e10b2ea9762c0fe8cb8e375ab27"),
            m("libxell.dll", "bin/libxell.dll", "d2030dcd694fda8f2ec7e044b13e6db8f0b56d4ba9113a5efad334e3f3ded8c7"),
            m("LICENSE.txt", "LICENSE.txt", "784be42c39a4a4d03cf85d88e15e59d75828fca773ce45b8dbfffbd7eaf208df"),
        ],
        default: false,
        needs: Needs::Any,
        trust: Trust::Pin,
        signed: &[],
        source_ref: "runtimes.rs:285-316",
    },
    Component {
        id: "streamline",
        title: "NVIDIA Streamline (DLSS Frame Generation y Reflex)",
        version: "2.14.16",
        folder: "streamline",
        source: Source::Archive { url: "https://github.com/NVIDIA-RTX/Streamline/releases/download/v2.14.16/streamline-sdk-v2.14.16.zip", pin: Some("32041e51db0cab709a271b72a352281b690c2abbd669a827809401a5dd23956b") },
        members: &[
            m("sl.interposer.dll", "bin/x64/sl.interposer.dll", "b1d7395aebd7b9722841d64dcf7433680020b6a8e421f851c16d5ba0c2182edf"),
            m("sl.common.dll", "bin/x64/sl.common.dll", "38eea3b4209afc455636ea372b5933d65fcc13becec6c84d101dcfc4d8648f75"),
            m("sl.dlss_g.dll", "bin/x64/sl.dlss_g.dll", "3ed9538df724993bea8a050195a6a78b9c8c8a566d5b05ade477aab3c390e90f"),
            m("sl.reflex.dll", "bin/x64/sl.reflex.dll", "443577e869352436ff7ec8f4d9c90418d3e95368436ce219261e0f4f07a38122"),
            m("sl.pcl.dll", "bin/x64/sl.pcl.dll", "5698c38e722318681f215c9fe68e45b9bedd51378acc699d8eee26e961e57770"),
            m("nvngx_dlssg.dll", "bin/x64/nvngx_dlssg.dll", "8d59d49b36410dd6b62fef2503a5871d347415bd85d943fa0848563a95dd50c7"),
        ],
        default: true,
        needs: Needs::Any,
        // larp-gpu streamline.rs:600: VODKA refuses an interposer without a valid signature.
        trust: Trust::Signed,
        signed: &["sl.interposer.dll"],
        source_ref: "runtimes.rs:317-359",
    },
];

pub fn lookup(id: &str) -> Res<&'static Component> {
    CATALOG.iter().find(|c| c.id == id).ok_or_else(|| format!("{id} no es un componente de VODKA"))
}

impl Component {
    fn is_nr(&self) -> bool {
        matches!(self.id, "dlss-nr" | "dlss-nr-compat")
    }
    fn download_limit(&self) -> u64 {
        if self.is_nr() { NR_ARCHIVE_SIZE } else { MAX_DOWNLOAD }
    }
    fn member_limit(&self) -> u64 {
        if self.is_nr() { NR_MAX_MEMBER } else { MAX_MEMBER }
    }
    fn dir(&self, root: &Path) -> PathBuf {
        if self.folder.is_empty() { root.to_path_buf() } else { root.join(self.folder) }
    }
    pub fn target(&self, root: &Path, mem: &Member) -> PathBuf {
        self.dir(root).join(mem.name)
    }
    #[allow(dead_code)]
    pub fn members(&self) -> &'static [Member] {
        self.members
    }
    fn signature_applies(&self, mem: &Member) -> bool {
        matches!(self.trust, Trust::Nvidia | Trust::Signed) && (self.signed.is_empty() || self.signed.contains(&mem.name))
    }
    fn expected_signer(&self) -> Option<&'static str> {
        (self.trust == Trust::Nvidia).then_some(NVIDIA_SIGNER)
    }
    /// Where the files come from, for the interface: the publisher's host and repository.
    pub fn origin(&self) -> String {
        let url = match self.source {
            Source::Archive { url, .. } => url,
            Source::Files { base } => base,
        };
        let rest = url.trim_start_matches("https://");
        let parts: Vec<&str> = rest.split('/').collect();
        if parts.first() == Some(&"github.com") && parts.len() >= 3 {
            format!("github.com/{}/{}", parts[1], parts[2])
        } else {
            parts.first().copied().unwrap_or("").to_string()
        }
    }
}

// ---------- hashing ----------

/// Hashes already worked out, by path and the (size, mtime) they had: the runtime DLLs are
/// ~160 MB and are checked on every visit to «jugar», every launch and several pages.
static HASHES: std::sync::Mutex<Option<std::collections::HashMap<PathBuf, (u64, std::time::SystemTime, String)>>> = std::sync::Mutex::new(None);

/// A file changed this recently is hashed again each time (as git does with "racily clean"
/// entries): two writes inside the clock's resolution could leave the same size and mtime.
const SETTLED: std::time::Duration = std::time::Duration::from_secs(3);

/// The SHA-256 of an installed file, from the memo while its size and mtime stay the same.
pub fn sha256_file(p: &Path) -> Option<String> {
    let stamp = |p: &Path| fs::metadata(p).ok().and_then(|m| Some((m.len(), m.modified().ok()?)));
    let (len, mtime) = stamp(p)?;
    if let Some((l, t, h)) = HASHES.lock().unwrap().as_ref().and_then(|m| m.get(p)) {
        if *l == len && *t == mtime {
            return Some(h.clone());
        }
    }
    let h = sha256_raw(p)?;
    let settled = std::time::SystemTime::now().duration_since(mtime).is_ok_and(|d| d >= SETTLED);
    // only kept when the file did not change while it was being read
    if settled && stamp(p) == Some((len, mtime)) {
        HASHES.lock().unwrap().get_or_insert_with(Default::default).insert(p.to_path_buf(), (len, mtime, h.clone()));
    }
    Some(h)
}

/// The SHA-256 read from the disk every time (what was just downloaded is always checked this way).
fn sha256_raw(p: &Path) -> Option<String> {
    let mut f = File::open(p).ok()?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Some(hex(&h.finalize()))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

// ---------- signatures ----------

/// The Authenticode check of one file: Windows' own verdict and the signer's simple name.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Signature {
    /// Windows' status: "Valid", "NotSigned", "HashMismatch", ...
    pub status: String,
    pub signer: String,
}

/// Asks Windows (Get-AuthenticodeSignature, which uses WinVerifyTrust) about `path`.
pub fn authenticode(path: &Path) -> Res<Signature> {
    // The path travels in an environment variable, never inside the script (PowerShell also takes
    // typographic quotes as quotes, so escaping ' alone is not enough).
    let script = "$s = Get-AuthenticodeSignature -LiteralPath $env:OCASO_FILE; $n = if ($s.SignerCertificate) { $s.SignerCertificate.GetNameInfo([System.Security.Cryptography.X509Certificates.X509NameType]::SimpleName, $false) } else { '' }; [Console]::Out.Write(\"$($s.Status)|$n\")";
    let out = hidden_command("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("OCASO_FILE", path)
        .output()
        .map_err(err("comprobar la firma digital"))?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let (status, signer) = text.split_once('|').ok_or_else(|| format!("Windows no supo decir la firma de {}", path.display()))?;
    Ok(Signature { status: status.trim().to_string(), signer: signer.trim().to_string() })
}

/// The signature `comp` needs of `file`, checked: Ok when it has it.
fn check_signature(comp: &Component, mem: &Member, file: &Path, verify: &dyn Fn(&Path) -> Res<Signature>) -> Res<()> {
    if !comp.signature_applies(mem) {
        return Ok(());
    }
    let sig = verify(file)?;
    if sig.status != "Valid" {
        return Err(format!("{}: {} no tiene una firma digital válida ({}), no lo instalo", comp.title, mem.name, sig.status));
    }
    if let Some(want) = comp.expected_signer() {
        if sig.signer != want {
            return Err(format!("{}: {} está firmado por «{}», no por {want}: no lo instalo", comp.title, mem.name, sig.signer));
        }
    }
    Ok(())
}

// ---------- the graphics card ----------

/// What Ocaso knows of the card, for compatibility. `rtx_gen` 20/30/40/50; `driver` 610.88 as 61088.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Card {
    pub vendor: String,
    pub name: String,
    pub rtx_gen: Option<u32>,
    pub driver: Option<u32>,
    pub driver_text: String,
    pub vram_mb: u32,
}

impl Card {
    pub fn nvidia(&self) -> bool {
        self.vendor == "nvidia"
    }
}

/// "610.88" as 61088 (NVIDIA's driver numbering, as nvidia-smi prints it).
pub fn driver_number(text: &str) -> Option<u32> {
    let (a, b) = text.trim().split_once('.')?;
    let major: u32 = a.trim().parse().ok()?;
    let minor: String = b.chars().take_while(|c| c.is_ascii_digit()).collect();
    let minor: u32 = format!("{minor:0<2}").get(..2)?.parse().ok()?;
    Some(major * 100 + minor)
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Compat {
    /// "ok", "no" (this card cannot use it), "driver" (needs a newer driver), "unknown".
    pub state: String,
    pub reason: String,
}

pub fn compatibility(comp: &Component, card: &Card) -> Compat {
    let ok = |r: &str| Compat { state: "ok".into(), reason: r.into() };
    match comp.needs {
        Needs::Any => ok("sirve para cualquier gráfica"),
        Needs::Rtx { from, to, driver } => {
            if card.vendor.is_empty() {
                return Compat { state: "unknown".into(), reason: "no he podido leer tu gráfica".into() };
            }
            if !card.nvidia() {
                return Compat { state: "no".into(), reason: "es solo para gráficas NVIDIA RTX".into() };
            }
            let Some(rgen) = card.rtx_gen else {
                return Compat { state: "no".into(), reason: "tu NVIDIA no es una RTX".into() };
            };
            if rgen < from || rgen > to {
                let want = if from == to { format!("RTX {from}") } else { format!("RTX {from} a {to}") };
                return Compat { state: "no".into(), reason: format!("es para {want}; la tuya es una RTX {rgen}") };
            }
            if let Some(min) = driver {
                match card.driver {
                    None => return Compat { state: "unknown".into(), reason: format!("pide el driver {} o más nuevo y no he podido leer el tuyo", min as f64 / 100.0) },
                    Some(d) if d < min => {
                        return Compat { state: "driver".into(), reason: format!("pide el driver {:.2} o más nuevo; tienes el {}", min as f64 / 100.0, card.driver_text) };
                    }
                    _ => {}
                }
            }
            ok(&format!("compatible con tu RTX {rgen}"))
        }
    }
}

// ---------- state ----------

#[derive(Clone, Debug, Serialize)]
pub struct Status {
    pub id: String,
    pub title: String,
    pub version: String,
    pub folder: String,
    /// "ok" (every file matches its pin), "missing" (none there), "partial" (some missing),
    /// "damaged" (a file differs from its pin: damaged, changed or another version).
    pub state: String,
    pub missing: Vec<String>,
    pub damaged: Vec<String>,
    pub default: bool,
    pub trust: Trust,
    /// The signature check of the installed files, when it applies and was asked for:
    /// "valid", "invalid: ..." or "" (not checked / does not apply).
    pub signature: String,
    pub compat: Compat,
    pub origin: String,
    /// What Ocaso kept from before its last change, which "restaurar" puts back.
    pub can_restore: bool,
    pub source_ref: String,
}

fn backup_dir(root: &Path, id: &str) -> PathBuf {
    root.join("enhanced").join("runtimes-anterior").join(id)
}

pub fn status(root: &Path, comp: &Component, card: &Card, check_signatures: bool) -> Status {
    let mut missing = vec![];
    let mut damaged = vec![];
    for mem in comp.members {
        let p = comp.target(root, mem);
        if !p.is_file() {
            missing.push(mem.name.to_string());
        } else if sha256_file(&p).as_deref() != Some(mem.sha256) {
            damaged.push(mem.name.to_string());
        }
    }
    // Only a license text missing: the component works ("ok"); reinstalling it brings the text back.
    let programs_missing = missing.iter().filter(|m| !is_license(m)).count();
    let state = if !damaged.is_empty() {
        "damaged"
    } else if missing.len() == comp.members.len() {
        "missing"
    } else if programs_missing > 0 {
        "partial"
    } else {
        "ok"
    };
    let mut signature = String::new();
    if check_signatures && state == "ok" && matches!(comp.trust, Trust::Nvidia | Trust::Signed) {
        signature = "valid".into();
        for mem in comp.members.iter().filter(|m| comp.signature_applies(m)) {
            if let Err(e) = check_signature(comp, mem, &comp.target(root, mem), &authenticode) {
                signature = format!("invalid: {e}");
                break;
            }
        }
    }
    Status {
        id: comp.id.into(),
        title: comp.title.into(),
        version: comp.version.into(),
        folder: comp.folder.into(),
        state: state.into(),
        missing,
        damaged,
        default: comp.default,
        trust: comp.trust,
        signature,
        compat: compatibility(comp, card),
        origin: comp.origin(),
        can_restore: backup_dir(root, comp.id).join("ocaso-anterior.txt").is_file(),
        source_ref: comp.source_ref.into(),
    }
}

/// Every file of `comp` there and matching its pin.
pub fn verified(root: &Path, comp: &Component) -> bool {
    comp.members.iter().all(|mem| sha256_file(&comp.target(root, mem)).as_deref() == Some(mem.sha256))
}

/// Every program file of `comp` (all but license texts) there and matching its pin: what the game
/// needs for the component to work. VODKA's own install may lack a license text (SDL3's
/// sdl3-license.txt on 0.7.6), which changes nothing in the game.
pub fn usable(root: &Path, comp: &Component) -> bool {
    comp.members.iter().filter(|mem| !is_license(mem.name)).all(|mem| sha256_file(&comp.target(root, mem)).as_deref() == Some(mem.sha256))
}

/// The default components (what VODKA needs to start) with a program file (a DLL) missing or
/// different from its pin. A license text alone does not stop the game: `install_defaults` still
/// brings it back.
pub fn missing_defaults(root: &Path) -> Vec<&'static Component> {
    CATALOG
        .iter()
        .filter(|c| c.default && c.members.iter().any(|mem| mem.name.ends_with(".dll") && sha256_file(&c.target(root, mem)).as_deref() != Some(mem.sha256)))
        .collect()
}

/// Every default program file is there (a quick look, without hashing: for lists shown often).
/// License texts do not count: VODKA 0.7.6's own install has SDL3.dll but no sdl3-license.txt,
/// and a port shown as "falta configurar" for that was wrong.
pub fn defaults_present(root: &Path) -> bool {
    CATALOG.iter().filter(|c| c.default).all(|c| c.members.iter().filter(|mem| !is_license(mem.name)).all(|mem| c.target(root, mem).is_file()))
}

/// A license text of a component: shipped with it, never read by the game.
fn is_license(name: &str) -> bool {
    name.ends_with(".txt")
}

// ---------- download ----------

fn download(url: &str, dest: &Path, limit: u64, progress: &dyn Fn(u64, u64, &str), what: &str) -> Res<String> {
    let mut resp = reqwest::blocking::Client::builder()
        .user_agent(concat!("Ocaso/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .connect_timeout(std::time::Duration::from_secs(15))
        .timeout(std::time::Duration::from_secs(1800))
        .build()
        .map_err(err("preparar la descarga"))?
        .get(url)
        .send()
        .map_err(err("descargar"))?
        .error_for_status()
        .map_err(err("descargar"))?;
    let total = resp.content_length().unwrap_or(0);
    if total > limit {
        return Err(format!("{what}: la descarga es más grande de lo esperado, no la bajo"));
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
        if done > limit {
            return Err(format!("{what}: la descarga es más grande de lo esperado, descartada"));
        }
        f.write_all(&buf[..n]).map_err(err("guardar la descarga"))?;
        h.update(&buf[..n]);
        progress(done, total, what);
    }
    f.sync_all().map_err(err("guardar la descarga"))?;
    Ok(hex(&h.finalize()))
}

/// Puts one URL at a path and returns the SHA-256 of what it wrote. Swapped in tests.
pub type Fetch<'a> = &'a dyn Fn(&str, &Path, u64) -> Res<String>;

// ---------- install / repair / update / remove / restore ----------

/// Downloads `comp` into `stage` and checks every file there: its pin, its signature.
fn stage_files(comp: &Component, stage: &Path, fetch: Fetch, verify: &dyn Fn(&Path) -> Res<Signature>) -> Res<()> {
    match comp.source {
        Source::Archive { url, pin } => {
            let archive = stage.join("archivo.part");
            let got = fetch(url, &archive, comp.download_limit())?;
            if let Some(pin) = pin {
                if got != pin {
                    return Err(format!("{}: el SHA-256 del archivo descargado no es el esperado, descarga descartada", comp.title));
                }
            }
            let mut z = zip::ZipArchive::new(File::open(&archive).map_err(err("abrir la descarga"))?).map_err(err("leer la descarga"))?;
            for mem in comp.members {
                let e = z.by_name(mem.inside).map_err(|_| format!("{}: falta {} en la descarga", comp.title, mem.inside))?;
                let out = stage.join(mem.name);
                if let Some(parent) = out.parent() {
                    fs::create_dir_all(parent).map_err(err("descomprimir"))?;
                }
                let mut w = File::create(&out).map_err(err("descomprimir"))?;
                let limit = comp.member_limit();
                let n = std::io::copy(&mut e.take(limit + 1), &mut w).map_err(err("descomprimir"))?;
                if n > limit {
                    return Err(format!("{}: {} es más grande de lo esperado, no lo instalo", comp.title, mem.name));
                }
            }
            let _ = fs::remove_file(&archive);
        }
        Source::Files { base } => {
            for mem in comp.members {
                fetch(&format!("{base}/{}", mem.name), &stage.join(mem.name), comp.member_limit())?;
            }
        }
    }
    for mem in comp.members {
        if sha256_raw(&stage.join(mem.name)).as_deref() != Some(mem.sha256) {
            return Err(format!("{}: {} no coincide con su SHA-256, no lo instalo", comp.title, mem.name));
        }
        check_signature(comp, mem, &stage.join(mem.name), verify)?;
    }
    Ok(())
}

/// The two Neural Rendering backends keep apart: the unsigned openNR model must never be where
/// NGX looks for NVIDIA's (runtimes.rs:678-714). A linked folder is refused.
fn check_nr_dirs(root: &Path, comp: &Component) -> Res<()> {
    if !comp.is_nr() {
        return Ok(());
    }
    for d in ["dlss", "dlss-nr-compat"] {
        let p = root.join(d);
        if let Ok(md) = fs::symlink_metadata(&p) {
            if md.file_type().is_symlink() {
                return Err(format!("{d} es un enlace a otra carpeta: Neural Rendering necesita carpetas propias"));
            }
        }
    }
    let (a, b) = (root.join("dlss"), root.join("dlss-nr-compat"));
    if let (Ok(a), Ok(b)) = (a.canonicalize(), b.canonicalize()) {
        if a == b {
            return Err("dlss y dlss-nr-compat son la misma carpeta: Neural Rendering necesita carpetas propias".into());
        }
    }
    Ok(())
}

/// Replaces the targets of `names` with the files in `stage`, all or none. The files replaced are
/// moved to `keep` (the backup of what was there). `before_swap(i)` runs before the i-th swap
/// (tests use it to fail half-way).
fn commit(
    root: &Path,
    comp: &Component,
    members: &[Member],
    stage: &Path,
    keep: &Path,
    before_swap: &dyn Fn(usize) -> Res<()>,
) -> Res<()> {
    // 1. Copy each new file beside its target, under a temporary name.
    let mut parts: Vec<(PathBuf, PathBuf)> = vec![];
    let cleanup = |parts: &[(PathBuf, PathBuf)]| {
        for (p, _) in parts {
            let _ = fs::remove_file(p);
        }
    };
    for mem in members {
        let to = comp.target(root, mem);
        if let Some(parent) = to.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                cleanup(&parts);
                return Err(format!("crear la carpeta: {e}"));
            }
        }
        let part = to.with_file_name(format!("{}.ocaso-part", mem.name.rsplit('/').next().unwrap_or(mem.name)));
        if let Err(e) = fs::copy(stage.join(mem.name), &part) {
            cleanup(&parts);
            let _ = fs::remove_file(&part);
            return Err(format!("copiar {}: {e}", mem.name));
        }
        parts.push((part, to));
    }
    // 2. Swap: the old file aside (`.ocaso-old`), the new one in. Undo everything on a failure.
    let mut swapped: Vec<(PathBuf, Option<PathBuf>)> = vec![];
    let undo = |swapped: &[(PathBuf, Option<PathBuf>)]| {
        for (to, old) in swapped.iter().rev() {
            let _ = fs::remove_file(to);
            if let Some(old) = old {
                let _ = fs::rename(old, to);
            }
        }
    };
    for (i, (part, to)) in parts.iter().enumerate() {
        let step = (|| -> Res<Option<PathBuf>> {
            before_swap(i)?;
            let old = if to.exists() {
                let old = to.with_file_name(format!("{}.ocaso-old", to.file_name().unwrap().to_string_lossy()));
                let _ = fs::remove_file(&old);
                fs::rename(to, &old).map_err(err("apartar el archivo anterior"))?;
                Some(old)
            } else {
                None
            };
            if let Err(e) = fs::rename(part, to) {
                if let Some(old) = &old {
                    let _ = fs::rename(old, to);
                }
                return Err(format!("poner {}: {e}", to.display()));
            }
            Ok(old)
        })();
        match step {
            Ok(old) => swapped.push((to.clone(), old)),
            Err(e) => {
                undo(&swapped);
                cleanup(&parts);
                return Err(format!("{}: {e}. Lo dejo todo como estaba.", comp.title));
            }
        }
    }
    // 3. Done: what was replaced becomes the backup "restaurar" can bring back.
    keep_previous(keep, comp, swapped.iter().filter_map(|(to, old)| old.as_ref().map(|o| (to, o))));
    Ok(())
}

/// Moves the replaced files into `keep` (one generation), with a note of what they were.
fn keep_previous<'a>(keep: &Path, comp: &Component, olds: impl Iterator<Item = (&'a PathBuf, &'a PathBuf)>) {
    let olds: Vec<_> = olds.collect();
    let _ = fs::remove_dir_all(keep);
    if olds.is_empty() {
        return;
    }
    if fs::create_dir_all(keep).is_err() {
        for (_, o) in olds {
            let _ = fs::remove_file(o);
        }
        return;
    }
    let mut names = vec![];
    for (to, old) in olds {
        let name = to.file_name().unwrap().to_string_lossy().into_owned();
        if fs::rename(old, keep.join(&name)).is_err() && fs::copy(old, keep.join(&name)).is_ok() {
            let _ = fs::remove_file(old);
        }
        names.push(name);
    }
    let _ = fs::write(keep.join("ocaso-anterior.txt"), format!("{}\n{}\n{}\n", comp.id, crate::util::stamp(), names.join("\n")));
}

/// Installs, repairs or updates `comp` (all its files, checked) in `root`. `fetch` downloads,
/// `verify` checks a signature, `before_swap` is a test hook. Nothing changes on any failure.
pub fn install_with(
    root: &Path,
    comp: &Component,
    fetch: Fetch,
    verify: &dyn Fn(&Path) -> Res<Signature>,
    before_swap: &dyn Fn(usize) -> Res<()>,
) -> Res<()> {
    check_nr_dirs(root, comp)?;
    static RUN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let run = RUN.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let stage = std::env::temp_dir().join(format!("ocaso-rt-{}-{}-{}-{run}", comp.id, std::process::id(), crate::util::stamp()));
    let _ = fs::remove_dir_all(&stage);
    fs::create_dir_all(&stage).map_err(err("crear una carpeta temporal"))?;
    let result = stage_files(comp, &stage, fetch, verify).and_then(|_| commit(root, comp, comp.members, &stage, &backup_dir(root, comp.id), before_swap));
    let _ = fs::remove_dir_all(&stage);
    result
}

/// Installs (or repairs, or brings to the pinned version) one component from its publisher.
pub fn install(root: &Path, id: &str, progress: impl Fn(u64, u64, &str)) -> Res<String> {
    crate::util::ensure_no_port_running("cambiar los componentes de VODKA")?;
    let comp = lookup(id)?;
    let what = format!("descargando {} {}", comp.title, comp.version);
    let fetch = |url: &str, dest: &Path, limit: u64| download(url, dest, limit, &progress, &what);
    install_with(root, comp, &fetch, &authenticode, &|_| Ok(()))?;
    Ok(format!("{} {} instalado y comprobado", comp.title, comp.version))
}

/// Installs every default component that is missing or differs from its pin (what VODKA needs
/// to start), one transaction each. Returns the titles installed.
pub fn install_defaults(root: &Path, progress: impl Fn(u64, u64, &str)) -> Res<Vec<String>> {
    let mut done = vec![];
    for comp in CATALOG.iter().filter(|c| c.default && !verified(root, c)) {
        let what = format!("descargando {} {}", comp.title, comp.version);
        let fetch = |url: &str, dest: &Path, limit: u64| download(url, dest, limit, &progress, &what);
        progress(0, 0, &what);
        install_with(root, comp, &fetch, &authenticode, &|_| Ok(()))?;
        done.push(format!("{} {}", comp.title, comp.version));
    }
    Ok(done)
}

/// Takes an optional component out. Its files go to the backup, so "restaurar" can undo it.
pub fn remove(root: &Path, id: &str) -> Res<String> {
    crate::util::ensure_no_port_running("cambiar los componentes de VODKA")?;
    let comp = lookup(id)?;
    if comp.default {
        return Err(format!("{} hace falta para jugar con VODKA: se puede reparar, no quitar", comp.title));
    }
    let keep = backup_dir(root, comp.id);
    let mut moved: Vec<(PathBuf, PathBuf)> = vec![];
    for mem in comp.members {
        let to = comp.target(root, mem);
        if !to.is_file() {
            continue;
        }
        let old = to.with_file_name(format!("{}.ocaso-old", to.file_name().unwrap().to_string_lossy()));
        let _ = fs::remove_file(&old);
        if let Err(e) = fs::rename(&to, &old) {
            for (to, old) in moved.iter().rev() {
                let _ = fs::rename(old, to);
            }
            return Err(format!("{}: no he podido quitar {} ({e}). Lo dejo todo como estaba.", comp.title, mem.name));
        }
        moved.push((to, old));
    }
    if moved.is_empty() {
        return Ok(format!("{} no estaba instalado", comp.title));
    }
    keep_previous(&keep, comp, moved.iter().map(|(a, b)| (a, b)));
    Ok(format!("{} quitado. Puedes restaurarlo desde aquí.", comp.title))
}

/// Puts back what Ocaso's last change of `id` replaced or removed (`enhanced\runtimes-anterior`).
/// The files restored are checked against the pin like any other: if they were another version,
/// the list says so.
pub fn restore(root: &Path, id: &str) -> Res<String> {
    crate::util::ensure_no_port_running("cambiar los componentes de VODKA")?;
    let comp = lookup(id)?;
    let keep = backup_dir(root, comp.id);
    let note = fs::read_to_string(keep.join("ocaso-anterior.txt")).map_err(|_| format!("no hay nada guardado de {} para restaurar", comp.title))?;
    if note.lines().next() != Some(comp.id) {
        return Err("la copia guardada no es de este componente".into());
    }
    // Stage the saved files as a component of their own and commit them like an install.
    let stage = std::env::temp_dir().join(format!("ocaso-rt-restore-{}-{}", comp.id, std::process::id()));
    let _ = fs::remove_dir_all(&stage);
    fs::create_dir_all(&stage).map_err(err("crear una carpeta temporal"))?;
    let mut present = vec![];
    for mem in comp.members {
        let name = mem.name.rsplit('/').next().unwrap_or(mem.name);
        let saved = keep.join(name);
        if saved.is_file() {
            if let Some(parent) = stage.join(mem.name).parent() {
                let _ = fs::create_dir_all(parent);
            }
            fs::copy(&saved, stage.join(mem.name)).map_err(err("preparar la copia"))?;
            present.push(mem.name);
        }
    }
    let saved: Vec<Member> = comp.members.iter().filter(|m| present.contains(&m.name)).map(|m| Member { name: m.name, inside: m.inside, sha256: m.sha256 }).collect();
    // The current files become the new backup, so a restore can be undone too.
    let side = std::env::temp_dir().join(format!("ocaso-rt-restore-keep-{}-{}", comp.id, std::process::id()));
    let r = commit(root, comp, &saved, &stage, &side, &|_| Ok(()));
    let _ = fs::remove_dir_all(&stage);
    r?;
    let _ = fs::remove_dir_all(&keep);
    if side.is_dir() {
        if fs::rename(&side, &keep).is_err() {
            let _ = crate::util::copy_dir(&side, &keep);
        }
        let _ = fs::remove_dir_all(&side);
    }
    Ok(if verified(root, comp) {
        format!("{} restaurado; coincide con su SHA-256", comp.title)
    } else {
        format!("{} restaurado, pero no coincide con el SHA-256 de VODKA 0.7.5: puede ser otra versión", comp.title)
    })
}

// ---------- what the current settings need ----------

/// One component the settings ask for, with why.
#[derive(Clone, Debug, Serialize)]
pub struct Need {
    pub id: String,
    pub title: String,
    /// Spanish, for the interface: which setting asks for it.
    pub why: String,
    /// The component is verified (every file matches its pin).
    pub ready: bool,
}

/// Which components `settings` (settings.ini values, "default" included) ask for on `card`. The
/// rules are VODKA's own recommendation (launcher/src/runtimePlan.ts:24-52): the window and
/// Direct3D always; the upscaler chosen; Ray Reconstruction with DLSS; Frame Warp on an NVIDIA
/// card; the frame generator and, for DLSS, Streamline. Added for Ocaso: the Neural Rendering
/// backend for the card's generation, when it is on.
pub fn wanted(settings: &dyn Fn(&str) -> String, card: &Card) -> Vec<(&'static str, &'static str)> {
    let nvidia = card.nvidia();
    let provider = |v: String| -> String {
        if v == "default" || (!nvidia && v == "dlss") { if nvidia { "dlss".into() } else { "fsr".into() } } else { v }
    };
    let up = provider(settings("upscaler"));
    let fg = provider(settings("frame_generator"));
    let rgen = settings("frame_generation");
    let mut out: Vec<(&'static str, &'static str)> = vec![("agility", "lo usa siempre"), ("sdl", "lo usa siempre")];
    match up.as_str() {
        "dlss" => out.push(("dlss", "el escalado es DLSS")),
        "fsr" => out.push(("fsr", "el escalado es FSR")),
        "xess" => out.push(("xess", "el escalado es XeSS")),
        _ => {}
    }
    if up == "dlss" && settings("ray_reconstruction") == "on" {
        out.push(("dlss-rr", "Ray Reconstruction está activado"));
    }
    if nvidia && settings("frame_warp") == "on" {
        out.push(("dlss-latewarp", "Reflex 2 Frame Warp está activado"));
    }
    if !matches!(rgen.as_str(), "default" | "off") {
        match fg.as_str() {
            "dlss" => {
                out.push(("dlss", "la generación de frames es DLSS"));
                out.push(("streamline", "la generación de frames es DLSS"));
            }
            "fsr" => out.push(("fsr", "la generación de frames es FSR")),
            "xess" => out.push(("xess", "la generación de frames es XeSS")),
            _ => {}
        }
    }
    if settings("neural_rendering") == "on" && nvidia {
        match card.rtx_gen {
            Some(50) => out.push(("dlss-nr", "Neural Rendering está activado (RTX 50)")),
            Some(g) if (20..=40).contains(&g) => out.push(("dlss-nr-compat", "Neural Rendering está activado (RTX 20 a 40)")),
            _ => {}
        }
    }
    let mut seen = vec![];
    out.retain(|(id, _)| if seen.contains(id) { false } else { seen.push(*id); true });
    out
}

/// The components the current settings need, each with whether it is verified.
pub fn needs(root: &Path, settings: &dyn Fn(&str) -> String, card: &Card) -> Vec<Need> {
    wanted(settings, card)
        .into_iter()
        .filter_map(|(id, why)| {
            let comp = lookup(id).ok()?;
            Some(Need { id: id.into(), title: comp.title.into(), why: why.into(), ready: usable(root, comp) })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn a_missing_license_text_is_not_a_missing_component() {
        let root = tmp("lic");
        for c in CATALOG.iter().filter(|c| c.default) {
            for mem in c.members.iter().filter(|m| !is_license(m.name)) {
                let p = c.target(&root, mem);
                fs::create_dir_all(p.parent().unwrap()).unwrap();
                fs::write(p, b"x").unwrap();
            }
        }
        assert!(defaults_present(&root), "SDL3.dll without sdl3-license.txt is a VODKA that is set up");
        let sdl = lookup("sdl").unwrap();
        fs::remove_file(sdl.target(&root, &sdl.members[0])).unwrap();
        assert!(!defaults_present(&root), "a missing DLL still counts");
        let _ = fs::remove_dir_all(&root);
    }

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ocaso-rt-test-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn sha(b: &[u8]) -> String {
        hex(&Sha256::digest(b))
    }

    #[test]
    fn hash_memo_follows_size_and_mtime() {
        let d = tmp("memo");
        let f = d.join("a.dll");
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        let write = |b: &[u8], t: std::time::SystemTime| {
            fs::write(&f, b).unwrap();
            File::options().write(true).open(&f).unwrap().set_modified(t).unwrap();
        };
        write(b"one", old);
        assert_eq!(sha256_file(&f), Some(sha(b"one")));
        assert!(HASHES.lock().unwrap().as_ref().unwrap().contains_key(&f), "a settled file is remembered");
        // same size and mtime: the memo answers (proved by a content change it cannot see)
        write(b"two", old);
        assert_eq!(sha256_file(&f), Some(sha(b"one")));
        // another mtime: hashed again
        write(b"two", old + std::time::Duration::from_secs(1));
        assert_eq!(sha256_file(&f), Some(sha(b"two")));
        // another size: hashed again
        write(b"three", old + std::time::Duration::from_secs(1));
        assert_eq!(sha256_file(&f), Some(sha(b"three")));
        // just written: never remembered, so a same-size rewrite right after is still seen
        let g = d.join("b.dll");
        fs::write(&g, b"new a").unwrap();
        assert_eq!(sha256_file(&g), Some(sha(b"new a")));
        assert!(!HASHES.lock().unwrap().as_ref().unwrap().contains_key(&g));
        fs::write(&g, b"old a").unwrap();
        assert_eq!(sha256_file(&g), Some(sha(b"old a")));
        assert_eq!(sha256_file(&d.join("none.dll")), None);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn catalog_matches_vodka_075() {
        let ids: Vec<_> = CATALOG.iter().map(|c| c.id).collect();
        assert_eq!(ids, ["agility", "sdl", "dlss", "dlss-rr", "dlss-latewarp", "dlss-nr", "dlss-nr-compat", "fsr", "xess", "streamline"]);
        assert!(lookup("mfg").is_err() && lookup("dlss-int8").is_err(), "third-party patches stay out");
        for c in CATALOG {
            for mem in c.members {
                assert_eq!(mem.sha256.len(), 64, "{} {}", c.id, mem.name);
                assert!(mem.sha256.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()), "{} {}", c.id, mem.name);
                assert_eq!(mem.inside.is_empty(), matches!(c.source, Source::Files { .. }), "{}", c.id);
            }
            let url = match c.source { Source::Archive { url, .. } => url, Source::Files { base } => base };
            assert!(url.starts_with("https://"), "{}", c.id);
        }
        let warp = lookup("dlss-latewarp").unwrap();
        assert_eq!((warp.folder, warp.members[0].name, warp.version), ("dlss", "nvngx_latewarp.dll", "310.7"));
        assert_eq!(warp.trust, Trust::Nvidia);
        assert_eq!(lookup("dlss-nr-compat").unwrap().trust, Trust::UnsignedPinned);
        assert_ne!(lookup("dlss-nr").unwrap().members[0].sha256, lookup("dlss-nr-compat").unwrap().members[0].sha256);
        assert_eq!(lookup("sdl").unwrap().members[1].name, "sdl3-license.txt");
        assert_eq!(driver_number("610.88"), Some(61088));
        assert_eq!(driver_number("621.24"), Some(62124));
        assert_eq!(driver_number("566.3"), Some(56630));
    }

    fn rtx(rgen: u32, driver: &str) -> Card {
        Card { vendor: "nvidia".into(), name: format!("RTX {rgen}70"), rtx_gen: Some(rgen), driver: driver_number(driver), driver_text: driver.into(), vram_mb: 8192 }
    }

    #[test]
    fn compatibility_follows_generation_and_driver() {
        let nr = lookup("dlss-nr").unwrap();
        let compat = lookup("dlss-nr-compat").unwrap();
        assert_eq!(compatibility(nr, &rtx(50, "621.24")).state, "ok");
        assert_eq!(compatibility(nr, &rtx(40, "621.24")).state, "no");
        assert_eq!(compatibility(compat, &rtx(30, "621.24")).state, "ok");
        assert_eq!(compatibility(compat, &rtx(30, "566.36")).state, "driver");
        assert_eq!(compatibility(compat, &rtx(50, "621.24")).state, "no");
        let amd = Card { vendor: "amd".into(), name: "AMD Radeon RX 7800 XT".into(), ..Default::default() };
        assert_eq!(compatibility(lookup("dlss-latewarp").unwrap(), &amd).state, "no");
        assert_eq!(compatibility(lookup("fsr").unwrap(), &amd).state, "ok");
    }

    #[test]
    fn plan_recommends_like_vodka() {
        let card = rtx(50, "621.24");
        fn s(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> String {
            move |k: &str| pairs.iter().find(|(a, _)| *a == k).map(|(_, v)| v.to_string()).unwrap_or("default".into())
        }
        fn ids(w: Vec<(&'static str, &'static str)>) -> Vec<&'static str> {
            w.into_iter().map(|(i, _)| i).collect()
        }
        assert_eq!(ids(wanted(&s(&[]), &card)), ["agility", "sdl", "dlss"]);
        let warp = s(&[("frame_warp", "on"), ("frame_generation", "2x")]);
        assert_eq!(ids(wanted(&warp, &card)), ["agility", "sdl", "dlss", "dlss-latewarp", "streamline"]);
        let nr = s(&[("neural_rendering", "on"), ("ray_reconstruction", "on")]);
        assert_eq!(ids(wanted(&nr, &card)), ["agility", "sdl", "dlss", "dlss-rr", "dlss-nr"]);
        assert!(ids(wanted(&nr, &rtx(30, "621.24"))).contains(&"dlss-nr-compat"));
        let amd = Card { vendor: "amd".into(), ..Default::default() };
        assert_eq!(ids(wanted(&warp, &amd)), ["agility", "sdl", "fsr"]);
    }

    /// A component made of test files, served by a fake download.
    fn fake(members: &'static [Member]) -> Component {
        Component { id: "dlss-rr", title: "Prueba", version: "1", folder: "pr", source: Source::Files { base: "https://example.invalid" }, members, default: false, needs: Needs::Any, trust: Trust::Pin, signed: &[], source_ref: "" }
    }

    fn served<'a>(files: &'a [(&'a str, &'a [u8])]) -> impl Fn(&str, &Path, u64) -> Res<String> + 'a {
        move |url: &str, dest: &Path, _| {
            let name = url.rsplit('/').next().unwrap();
            let (_, b) = files.iter().find(|(n, _)| *n == name).ok_or("404")?;
            fs::write(dest, b).unwrap();
            Ok(sha(b))
        }
    }

    fn no_sig(_: &Path) -> Res<Signature> {
        Err("no signature check expected".into())
    }

    #[test]
    fn bad_hash_changes_nothing() {
        let root = tmp("badhash");
        fs::create_dir_all(root.join("pr")).unwrap();
        fs::write(root.join("pr").join("a.dll"), b"old a").unwrap();
        let good = sha(b"new a");
        let members: &'static [Member] = Box::leak(vec![Member { name: "a.dll", inside: "", sha256: Box::leak(good.into_boxed_str()) }].into_boxed_slice());
        let comp = fake(members);
        let r = install_with(&root, &comp, &served(&[("a.dll", b"tampered")]), &no_sig, &|_| Ok(()));
        assert!(r.unwrap_err().contains("SHA-256"));
        assert_eq!(fs::read(root.join("pr").join("a.dll")).unwrap(), b"old a");
        assert_eq!(fs::read_dir(root.join("pr")).unwrap().count(), 1, "no stray files");
        assert!(!backup_dir(&root, comp.id).exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn failure_half_way_is_undone_and_success_keeps_a_backup() {
        let root = tmp("halfway");
        fs::create_dir_all(root.join("pr")).unwrap();
        fs::write(root.join("pr").join("a.dll"), b"old a").unwrap();
        fs::write(root.join("pr").join("b.dll"), b"old b").unwrap();
        let members: &'static [Member] = Box::leak(
            vec![
                Member { name: "a.dll", inside: "", sha256: Box::leak(sha(b"new a").into_boxed_str()) },
                Member { name: "b.dll", inside: "", sha256: Box::leak(sha(b"new b").into_boxed_str()) },
                Member { name: "c.dll", inside: "", sha256: Box::leak(sha(b"new c").into_boxed_str()) },
            ]
            .into_boxed_slice(),
        );
        let comp = fake(members);
        let files: &[(&str, &[u8])] = &[("a.dll", b"new a"), ("b.dll", b"new b"), ("c.dll", b"new c")];
        let calls = Cell::new(0);
        let fail_third = |i: usize| -> Res<()> {
            calls.set(calls.get() + 1);
            if i == 2 { Err("disco lleno (simulado)".into()) } else { Ok(()) }
        };
        let r = install_with(&root, &comp, &served(files), &no_sig, &fail_third);
        assert!(r.unwrap_err().contains("como estaba"));
        assert_eq!(calls.get(), 3, "two swaps done before the failure");
        assert_eq!(fs::read(root.join("pr").join("a.dll")).unwrap(), b"old a");
        assert_eq!(fs::read(root.join("pr").join("b.dll")).unwrap(), b"old b");
        assert!(!root.join("pr").join("c.dll").exists());
        assert_eq!(fs::read_dir(root.join("pr")).unwrap().count(), 2, "no .ocaso-part or .ocaso-old left");

        // The same install without the failure goes through and keeps what it replaced.
        install_with(&root, &comp, &served(files), &no_sig, &|_| Ok(())).unwrap();
        assert!(verified(&root, &comp));
        let keep = backup_dir(&root, comp.id);
        assert_eq!(fs::read(keep.join("a.dll")).unwrap(), b"old a");
        assert_eq!(fs::read_dir(root.join("pr")).unwrap().count(), 3);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn signature_is_required_where_vodka_requires_it() {
        let root = tmp("sig");
        let members: &'static [Member] = Box::leak(vec![Member { name: "w.dll", inside: "", sha256: Box::leak(sha(b"warp").into_boxed_str()) }].into_boxed_slice());
        let mut comp = fake(members);
        comp.trust = Trust::Nvidia;
        let other = |_: &Path| -> Res<Signature> { Ok(Signature { status: "Valid".into(), signer: "Someone Else".into() }) };
        let r = install_with(&root, &comp, &served(&[("w.dll", b"warp")]), &other, &|_| Ok(()));
        assert!(r.unwrap_err().contains("NVIDIA Corporation"));
        let unsigned = |_: &Path| -> Res<Signature> { Ok(Signature { status: "NotSigned".into(), signer: String::new() }) };
        assert!(install_with(&root, &comp, &served(&[("w.dll", b"warp")]), &unsigned, &|_| Ok(())).is_err());
        assert!(!root.join("pr").join("w.dll").exists());
        let nvidia = |_: &Path| -> Res<Signature> { Ok(Signature { status: "Valid".into(), signer: NVIDIA_SIGNER.into() }) };
        install_with(&root, &comp, &served(&[("w.dll", b"warp")]), &nvidia, &|_| Ok(())).unwrap();
        assert!(verified(&root, &comp));
        // The openNR build is not signed by NVIDIA: its pin alone decides.
        comp.trust = Trust::UnsignedPinned;
        install_with(&root, &comp, &served(&[("w.dll", b"warp")]), &no_sig, &|_| Ok(())).unwrap();
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn nr_refuses_a_shared_folder() {
        let root = tmp("nrdirs");
        fs::create_dir_all(root.join("dlss")).unwrap();
        assert!(check_nr_dirs(&root, lookup("dlss-nr-compat").unwrap()).is_ok());
        // A junction from dlss-nr-compat to dlss (mklink /J needs no privileges).
        let st = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(root.join("dlss-nr-compat")).arg(root.join("dlss")).output();
        if st.is_ok_and(|o| o.status.success()) {
            assert!(check_nr_dirs(&root, lookup("dlss-nr-compat").unwrap()).is_err());
            let _ = fs::remove_dir(root.join("dlss-nr-compat"));
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn remove_and_restore_round_trip() {
        crate::util::TEST_IGNORE_RUNNING_GAME.store(true, std::sync::atomic::Ordering::SeqCst);
        let root = tmp("restore");
        let comp = lookup("dlss-latewarp").unwrap();
        let file = comp.target(&root, &comp.members[0]);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, b"whatever was there").unwrap();
        assert_eq!(status(&root, comp, &Card::default(), false).state, "damaged");
        remove(&root, "dlss-latewarp").unwrap();
        assert!(!file.exists());
        assert!(status(&root, comp, &Card::default(), false).can_restore);
        let msg = restore(&root, "dlss-latewarp").unwrap();
        assert!(msg.contains("no coincide"));
        assert_eq!(fs::read(&file).unwrap(), b"whatever was there");
        assert!(remove(&root, "dlss").is_err(), "a default component is repaired, not removed");
        let _ = fs::remove_dir_all(&root);
    }

    /// The real download of Frame Warp's runtime, its pin and NVIDIA's signature.
    #[test]
    #[ignore = "downloads nvngx_latewarp.dll (~0.9 MB) from skuza-oss/vodka-runtimes"]
    fn real_latewarp() {
        crate::util::TEST_IGNORE_RUNNING_GAME.store(true, std::sync::atomic::Ordering::SeqCst);
        let root = tmp("real-latewarp");
        install(&root, "dlss-latewarp", |_, _, _| ()).unwrap();
        let st = status(&root, lookup("dlss-latewarp").unwrap(), &Card::default(), true);
        assert_eq!((st.state.as_str(), st.signature.as_str()), ("ok", "valid"));
        let _ = fs::remove_dir_all(&root);
    }
}
