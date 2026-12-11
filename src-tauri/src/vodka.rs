//! VODKA (github.com/skuza-oss/vodka) played from Ocaso, without its own launcher.
//!
//! vodka.exe is a LarpCity fork: same command line (`run <game> --execute --console ...`), same
//! data layout (data\7952987A\settings.ini and saves), same cache folder. What it needs beyond
//! LarpCity is what its launcher (launcher/src-tauri/src/process.rs) adds: the shader-replace
//! folder from its zip, a few switches, and runtime files it does not ship and downloads from their
//! publishers. Ocaso downloads the same files from the same pinned addresses and checks every one
//! against the same SHA-256 its launcher pins (launcher/src-tauri/src/runtimes.rs); nothing is
//! taken from VODKA's repository itself.
//!
//! Installed by default: what the game needs to start (Direct3D 12 Agility SDK, SDL3) and what an
//! NVIDIA card uses (DLSS, Streamline for frame generation and Reflex, FSR as the fallback).
//! Not installed: MFG-Unlocker, a third-party DLL that patches Streamline, which VODKA's launcher
//! turns on by default; DLSS RR and the INT8 accelerator; Intel XeSS.

use crate::util::{err, hidden_command, Res};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

struct Member {
    /// Where it goes, under the package's folder.
    name: &'static str,
    /// Its path inside the archive ("" for a single-file download).
    inside: &'static str,
    sha256: &'static str,
}

enum Source {
    /// One archive; its own pin when its publisher gives a fixed one.
    Archive { url: &'static str, pin: Option<&'static str> },
    /// Single files under a fixed commit of their publisher's repository.
    Files { base: &'static str },
}

pub struct Package {
    pub id: &'static str,
    pub title: &'static str,
    /// Under VODKA's folder ("" for beside vodka.exe).
    folder: &'static str,
    source: Source,
    members: &'static [Member],
}

const fn m(name: &'static str, inside: &'static str, sha256: &'static str) -> Member {
    Member { name, inside, sha256 }
}

const DLSS_BASE: &str = "https://github.com/NVIDIA/DLSS/raw/9981c6350dc58c0ce21f024fd65e31e851c31689/lib/Windows_x86_64/rel";

pub const PACKAGES: &[Package] = &[
    Package {
        id: "agility",
        title: "Direct3D 12 Agility SDK 1.620.2 (Microsoft)",
        folder: "D3D12",
        source: Source::Archive { url: "https://api.nuget.org/v3-flatcontainer/microsoft.direct3d.d3d12/1.620.2/microsoft.direct3d.d3d12.1.620.2.nupkg", pin: None },
        members: &[
            m("D3D12Core.dll", "build/native/bin/x64/D3D12Core.dll", "70a6d47d335b4a15180544c01a35b84474522a369dc582d85fe057313a3aeaa0"),
            m("LICENSE.txt", "LICENSE.txt", "c30b054818f141f016901bbb6260069bed3bdb0ee30bbad52f389258ec1a50af"),
        ],
    },
    Package {
        id: "sdl",
        title: "SDL3 3.4.20 (ventana y mando)",
        folder: "",
        source: Source::Archive { url: "https://github.com/libsdl-org/SDL/releases/download/release-3.4.20/SDL3-3.4.20-win32-x64.zip", pin: None },
        members: &[
            m("SDL3.dll", "SDL3.dll", "66844f10251cc1c10619ed5d8e4e3224f564900ee6d69ba87d63de782addae40"),
            m("LICENSE.txt", "LICENSE.txt", "1c040b8271b37e5076359f8fd54240e371114112924d2df81ef87c7d6a1dfdfd"),
        ],
    },
    Package {
        id: "dlss",
        title: "NVIDIA DLSS 310.9.16",
        folder: "dlss",
        source: Source::Files { base: DLSS_BASE },
        members: &[m("nvngx_dlss.dll", "", "d00b5b0ab29c3ca101b70c3a5ecb3a01b7ef33766a3383a28a18623083e6123e")],
    },
    Package {
        id: "fsr",
        title: "AMD FidelityFX 2.4.0 (FSR)",
        folder: "fsr",
        source: Source::Files { base: "https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/raw/7539ae8b6568ad29ed78a753404351daf3b5cca7/Kits/FidelityFX/signedbin" },
        members: &[
            m("amd_fidelityfx_loader_dx12.dll", "", "e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb"),
            m("amd_fidelityfx_upscaler_dx12.dll", "", "aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace"),
            m("amd_fidelityfx_framegeneration_dx12.dll", "", "e6843252f58b0341a0d80f6a20bc0d840643ee95bc48c22cac08745344577bb6"),
        ],
    },
    Package {
        id: "streamline",
        title: "NVIDIA Streamline 2.14.16 (frame generation y Reflex)",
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
    },
];

/// The biggest archive accepted (Streamline's SDK is the largest, well under this).
const MAX_DOWNLOAD: u64 = 512 * 1024 * 1024;

fn sha256_file(p: &Path) -> Option<String> {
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
    Some(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn target(root: &Path, p: &Package, mem: &Member) -> PathBuf {
    let dir = if p.folder.is_empty() { root.to_path_buf() } else { root.join(p.folder) };
    dir.join(mem.name)
}

/// The packages with a file missing or different from its pin.
pub fn missing(root: &Path) -> Vec<&'static Package> {
    PACKAGES
        .iter()
        .filter(|p| p.members.iter().any(|mem| sha256_file(&target(root, p, mem)).as_deref() != Some(mem.sha256)))
        .collect()
}

/// Every runtime file is there (a quick look, without hashing: for lists shown often).
pub fn present(root: &Path) -> bool {
    PACKAGES.iter().all(|p| p.members.iter().all(|mem| target(root, p, mem).is_file()))
}

fn download(url: &str, dest: &Path, progress: &impl Fn(u64, u64, &str), what: &str) -> Res<String> {
    let mut resp = reqwest::blocking::Client::builder()
        .user_agent(concat!("Ocaso/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .build()
        .map_err(err("preparar la descarga"))?
        .get(url)
        .send()
        .map_err(err("descargar"))?
        .error_for_status()
        .map_err(err("descargar"))?;
    let total = resp.content_length().unwrap_or(0);
    if total > MAX_DOWNLOAD {
        return Err(format!("{what} es demasiado grande para ser lo esperado: no lo descargo"));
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
        if done > MAX_DOWNLOAD {
            return Err(format!("{what} es demasiado grande para ser lo esperado: descarga descartada"));
        }
        f.write_all(&buf[..n]).map_err(err("guardar la descarga"))?;
        h.update(&buf[..n]);
        progress(done, total, what);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Downloads every package `missing` reports, checks each file against its pin in a staging
/// folder, and only then puts it in place. A failure leaves what was there as it was.
pub fn install(root: &Path, progress: impl Fn(u64, u64, &str)) -> Res<Vec<String>> {
    let todo = missing(root);
    let mut done = vec![];
    for p in todo {
        let stage = std::env::temp_dir().join(format!("ocaso-vodka-{}-{}", p.id, crate::util::stamp()));
        let _ = fs::remove_dir_all(&stage);
        fs::create_dir_all(&stage).map_err(err("crear una carpeta temporal"))?;
        let result = (|| -> Res<()> {
            let what = format!("descargando {}", p.title);
            match &p.source {
                Source::Archive { url, pin } => {
                    let archive = stage.join("archivo.part");
                    let got = download(url, &archive, &progress, &what)?;
                    if let Some(pin) = pin {
                        if &got != pin {
                            return Err(format!("{}: el SHA-256 del archivo no es el esperado, descarga descartada", p.title));
                        }
                    }
                    let mut z = zip::ZipArchive::new(File::open(&archive).map_err(err("abrir la descarga"))?).map_err(err("leer la descarga"))?;
                    for mem in p.members {
                        let mut e = z.by_name(mem.inside).map_err(|_| format!("{}: falta {} en la descarga", p.title, mem.inside))?;
                        let out = stage.join(mem.name);
                        let mut w = File::create(&out).map_err(err("descomprimir"))?;
                        std::io::copy(&mut e, &mut w).map_err(err("descomprimir"))?;
                    }
                }
                Source::Files { base } => {
                    for mem in p.members {
                        download(&format!("{base}/{}", mem.name), &stage.join(mem.name), &progress, &what)?;
                    }
                }
            }
            for mem in p.members {
                if sha256_file(&stage.join(mem.name)).as_deref() != Some(mem.sha256) {
                    return Err(format!("{}: {} no coincide con su SHA-256, no lo instalo", p.title, mem.name));
                }
            }
            progress(0, 0, &format!("instalando {}", p.title));
            for mem in p.members {
                let to = target(root, p, mem);
                if let Some(parent) = to.parent() {
                    fs::create_dir_all(parent).map_err(err("crear la carpeta"))?;
                }
                let part = to.with_extension("ocaso-part");
                fs::copy(stage.join(mem.name), &part).map_err(err("copiar"))?;
                if to.exists() {
                    fs::remove_file(&to).map_err(err("sustituir un archivo"))?;
                }
                fs::rename(&part, &to).map_err(err("poner el archivo"))?;
            }
            Ok(())
        })();
        let _ = fs::remove_dir_all(&stage);
        result?;
        done.push(p.title.to_string());
    }
    Ok(done)
}

/// What vodka.exe needs that LarpCity does not, for `launch::plan`. `game_dir` is the game.
pub fn env(root: &Path, game_dir: &Path) -> Vec<(String, String)> {
    let s = |p: PathBuf| p.to_string_lossy().into_owned();
    let mut v = vec![
        ("LARP_LOG".into(), "info".into()),
        ("NO_COLOR".into(), "1".into()),
        ("LARP_GAME_DIR".into(), s(game_dir.to_path_buf())),
        ("LARP_SHADER_REPLACE".into(), s(root.join("shader-replace"))),
        ("LARP_DLSS_PATH".into(), s(root.join("dlss"))),
        ("LARP_FSR_PATH".into(), s(root.join("fsr"))),
        ("LARP_XESS_PATH".into(), s(root.join("xess"))),
        // Its launcher's defaults (LaunchOptions::default).
        ("LARP_RT".into(), "hardware".into()),
        ("LARP_SUBRENDER_WORKERS".into(), "8".into()),
        ("LARP_LAZY_PIPELINES".into(), "0".into()),
        ("LARP_PERF_OVERLAY".into(), "0".into()),
        ("LARP_ULTRAWIDE".into(), "0".into()),
    ];
    if root.join("streamline").join("sl.interposer.dll").is_file() {
        v.push(("LARP_STREAMLINE_DIR".into(), s(root.join("streamline"))));
    }
    v
}

/// Before playing, what VODKA's launcher does: register NVIDIA's shader-heap profile for
/// vodka.exe. Exit code 0 or 3: done or nothing to change. 2: it needs administrator rights once;
/// Windows asks the player. Only NVIDIA's driver profile for vodka.exe changes. Returns a line
/// for the player when something happened.
pub fn nvprofile(exe: &Path, root: &Path) -> Option<String> {
    if !crate::system::hardware().nvidia {
        return None;
    }
    let code = hidden_command(exe).arg("nvprofile").current_dir(root).status().ok()?.code();
    if code != Some(2) {
        return None;
    }
    let q = |p: &Path| p.to_string_lossy().replace('\'', "''");
    let cmd = format!(
        "$p = Start-Process -FilePath '{}' -ArgumentList 'nvprofile' -WorkingDirectory '{}' -Verb RunAs -Wait -PassThru -WindowStyle Hidden; exit $p.ExitCode",
        q(exe),
        q(root)
    );
    let ok = hidden_command("powershell").args(["-NoProfile", "-Command", &cmd]).status().is_ok_and(|s| s.success() || s.code() == Some(3));
    Some(if ok {
        "Perfil de NVIDIA para VODKA puesto (solo hacía falta una vez).".into()
    } else {
        "VODKA arranca sin su perfil de NVIDIA: Windows no dio permiso. Puede ir con tirones; vuelve a jugar para que lo pida otra vez.".into()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_are_well_formed() {
        for p in PACKAGES {
            for mem in p.members {
                assert_eq!(mem.sha256.len(), 64, "{} {}", p.id, mem.name);
                assert!(mem.sha256.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()), "{} {}", p.id, mem.name);
            }
        }
    }

    /// A VODKA its own launcher set up (OCASO_VODKA_ROOT, read only): its runtime files match
    /// Ocaso's pins, and the command "jugar" builds from a copy of them, printed for comparison.
    #[test]
    #[ignore = "needs a VODKA set up by its launcher and the game"]
    fn real_user_vodka_plan() {
        let Some(src) = std::env::var_os("OCASO_VODKA_ROOT").map(PathBuf::from) else { return };
        let game = std::env::var("OCASO_GAME_DIR").unwrap();
        let gone: Vec<_> = missing(&src).iter().map(|p| p.id).collect();
        assert!(gone.is_empty(), "its launcher's files differ from Ocaso's pins: {gone:?}");
        let root = std::env::temp_dir().join(format!("ocaso-vodka-plan-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("shader-replace")).unwrap();
        fs::write(root.join("vodka.exe"), b"").unwrap();
        for p in PACKAGES {
            for mem in p.members {
                let to = target(&root, p, mem);
                fs::create_dir_all(to.parent().unwrap()).unwrap();
                fs::copy(target(&src, p, mem), &to).unwrap();
            }
        }
        crate::setup::write_game_dir(&root, &game).unwrap();
        let paths = crate::util::Paths::new(&root.to_string_lossy()).unwrap();
        assert!(paths.vodka);
        let req = crate::launch::LaunchRequest { profile: crate::util::Profile::Main, series_s: true, intro: false, hdr: false, input: "auto".into(), prompts: "auto".into() };
        let plan = crate::launch::plan(&paths, &req).unwrap();
        println!("exe {}\nargs {:?}", plan.larp_exe, plan.args);
        for (k, v) in &plan.env {
            println!("  {k}={v}");
        }
        assert!(plan.larp_exe.ends_with("vodka.exe"));
        assert_eq!(&plan.args[..4], &["run".to_string(), format!("{}\\{}", crate::util::Paths::new(&root.to_string_lossy()).unwrap().game_dir().unwrap().display(), crate::util::TITLE_EXE), "--execute".into(), "--console".into()]);
        assert!(plan.env.iter().any(|(k, _)| k == "LARP_SHADER_REPLACE") && plan.env.iter().any(|(k, _)| k == "LARP_STREAMLINE_DIR"));
        assert!(!plan.env.iter().any(|(k, _)| k == "LARP_MFG_UNLOCKER" || k == "LARP_TRAINER"));
        let coop = crate::launch::LaunchRequest { profile: crate::util::Profile::Coop, ..req };
        assert!(crate::launch::plan(&paths, &coop).is_err(), "co-op is LarpCity's");
        let _ = fs::remove_dir_all(&root);
    }

    /// The real downloads, into a test folder: everything installs, checks, and a second run has
    /// nothing left to do.
    #[test]
    #[ignore = "downloads about 200 MB from Microsoft, NVIDIA, AMD and SDL"]
    fn real_runtimes() {
        let root = std::env::temp_dir().join(format!("ocaso-vodka-rt-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        assert_eq!(missing(&root).len(), PACKAGES.len());
        let done = install(&root, |_, _, _| ()).unwrap();
        println!("instalado: {}", done.join(", "));
        assert!(missing(&root).is_empty());
        assert!(root.join("D3D12").join("D3D12Core.dll").is_file() && root.join("SDL3.dll").is_file());
        assert!(install(&root, |_, _, _| ()).unwrap().is_empty(), "nothing to do the second time");
        let _ = fs::remove_dir_all(&root);
    }
}
