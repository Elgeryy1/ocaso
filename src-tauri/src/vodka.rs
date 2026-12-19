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
//! The runtime files themselves (catalog, pins, signatures, one-by-one installs) live in
//! `runtimes.rs`. Installed by default: what the game needs to start (Direct3D 12 Agility SDK,
//! SDL3) and what an NVIDIA card uses (DLSS, Streamline for frame generation and Reflex, FSR as
//! the fallback). Optional, from the "componentes" page: Ray Reconstruction, Reflex 2 Frame Warp,
//! the two Neural Rendering backends and Intel XeSS. Never: MFG-Unlocker and the INT8 accelerator.

use crate::util::hidden_command;
use std::path::{Path, PathBuf};

pub use crate::runtimes::Package;

/// The default packages with a program file missing or different from its pin.
pub fn missing(root: &Path) -> Vec<&'static Package> {
    crate::runtimes::missing_defaults(root)
}

/// Every default runtime file is there (a quick look, without hashing: for lists shown often).
pub fn present(root: &Path) -> bool {
    crate::runtimes::defaults_present(root)
}

/// Downloads every default package that is not verified, each checked in a staging folder and
/// put in place all at once. A failure leaves what was there as it was.
pub fn install(root: &Path, progress: impl Fn(u64, u64, &str)) -> crate::util::Res<Vec<String>> {
    crate::runtimes::install_defaults(root, progress)
}

/// What vodka.exe needs that LarpCity does not, for `launch::plan`: the fixed part of what VODKA
/// 0.7.5's launcher gives it to play (launcher/src-tauri/src/process/environment.rs `build`). The
/// options the player can change (resolution, Rain Fix, budgets...) come from
/// `vodka_settings::launch_additions`. `game_dir` is the game, `data_dir` the profile's data folder.
pub fn env(root: &Path, game_dir: &Path, data_dir: &Path) -> Vec<(String, String)> {
    let s = |p: &Path| p.to_string_lossy().into_owned();
    // Each runtime folder beside vodka.exe, or in the game's bin\ when it is there instead
    // (environment.rs:270-281, process/runtimes.rs:11-20).
    let runtime = |sub: &str, markers: &[&str]| -> PathBuf {
        [root.join(sub), game_dir.join("bin").join(sub)]
            .into_iter()
            .find(|d| markers.iter().any(|m| d.join(m).is_file()))
            .unwrap_or_else(|| root.join(sub))
    };
    let mut v = vec![
        // environment.rs:167
        ("LARP_LOG".into(), "info".into()),
        ("NO_COLOR".into(), "1".into()),
        // environment.rs:185-200
        ("LARP_GAME_DIR".into(), s(game_dir)),
        ("LARP_SHADER_REPLACE".into(), s(&root.join("shader-replace"))),
        // environment.rs:284-299
        ("LARP_DLSS_PATH".into(), s(&runtime("dlss", &["nvngx_dlss.dll"]))),
        ("LARP_FSR_PATH".into(), s(&runtime("fsr", &["amd_fidelityfx_loader_dx12.dll"]))),
        ("LARP_XESS_PATH".into(), s(&runtime("xess", &["libxess.dll", "libxess_fg.dll"]))),
        // environment.rs:422-424 (v0.8.1): always hardware ray tracing; ultrawide off unless the
        // launch option asks for it (vodka_settings::additions_from replaces this one then).
        ("LARP_RT".into(), "hardware".into()),
        ("LARP_ULTRAWIDE".into(), "0".into()),
        // environment.rs:413-421 with LaunchOptions::default (config.rs:137,139). LARP_SUBRENDER_WORKERS
        // is left unset by default since 0.6 (0 = the game picks by CPU threads, config.rs:93-94,136;
        // environment.rs:408-412); Ocaso set 8, the 0.5.5 default, before.
        ("LARP_LAZY_PIPELINES".into(), "0".into()),
        ("LARP_PERF_OVERLAY".into(), "0".into()),
        // Hitches reported from 50 ms instead of 65 (larp-gpu host.rs:2233-2243 at v0.8.1), for
        // the figures after each game (perf.rs, autotune.rs). It changes no translated shader
        // nor pipeline (pipeline/manifest.rs:158 lists it among the variables outside the cache key).
        ("LARP_HITCH_MS".into(), "50".into()),
    ];
    let streamline = runtime("streamline", &["sl.interposer.dll"]);
    if streamline.join("sl.interposer.dll").is_file() {
        // environment.rs:282-306
        v.push(("LARP_STREAMLINE_DIR".into(), s(&streamline)));
    }
    if let Some(b) = bindings_file(root, game_dir, data_dir) {
        v.push(("LARP_MNK_BINDINGS".into(), s(&b)));
    }
    v
}

/// The mouse and keyboard bindings vodka.exe should read: the same file VODKA's launcher would
/// point it at (environment.rs:228-263 with bindings.rs:199-227): `bindings.ini` in the game
/// folder, or in the data folder when only that one exists. Without either, the one vodka.exe
/// itself made beside it when Ocaso started it before (larp-hle gameinput/mnk.rs:1228-1260). None:
/// the variable stays unset and vodka.exe uses its own default place. Ocaso never writes the file.
pub fn bindings_file(root: &Path, game_dir: &Path, data_dir: &Path) -> Option<PathBuf> {
    let in_game = game_dir.join("bindings.ini");
    let in_data = data_dir.join("bindings.ini");
    let beside = root.join("bindings.ini");
    if in_game.is_file() {
        Some(in_game)
    } else if in_data.is_file() {
        Some(in_data)
    } else if beside.is_file() {
        Some(beside)
    } else {
        None
    }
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
    // The paths travel in environment variables, never inside the script: PowerShell also takes
    // typographic quotes (U+2018-U+201B) as quotes, so escaping ' alone is not enough.
    let cmd = "$p = Start-Process -FilePath $env:OCASO_EXE -ArgumentList 'nvprofile' -WorkingDirectory $env:OCASO_DIR -Verb RunAs -Wait -PassThru -WindowStyle Hidden; exit $p.ExitCode";
    let ok = hidden_command("powershell")
        .args(["-NoProfile", "-Command", cmd])
        .env("OCASO_EXE", exe)
        .env("OCASO_DIR", root)
        .status().is_ok_and(|s| s.success() || s.code() == Some(3));
    Some(if ok {
        "Perfil de NVIDIA para VODKA puesto (solo hacía falta una vez).".into()
    } else {
        "VODKA arranca sin su perfil de NVIDIA: Windows no dio permiso. Puede ir con tirones; vuelve a jugar para que lo pida otra vez.".into()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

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
        for p in crate::runtimes::CATALOG.iter().filter(|p| p.default) {
            for mem in p.members() {
                let to = p.target(&root, mem);
                fs::create_dir_all(to.parent().unwrap()).unwrap();
                fs::copy(p.target(&src, mem), &to).unwrap();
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
        assert!(crate::launch::plan(&paths, &coop).is_err(), "online games are started by the online mod's launcher");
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
        assert_eq!(missing(&root).len(), crate::runtimes::CATALOG.iter().filter(|p| p.default).count());
        let done = install(&root, |_, _, _| ()).unwrap();
        println!("instalado: {}", done.join(", "));
        assert!(missing(&root).is_empty());
        assert!(root.join("D3D12").join("D3D12Core.dll").is_file() && root.join("SDL3.dll").is_file());
        assert!(install(&root, |_, _, _| ()).unwrap().is_empty(), "nothing to do the second time");
        let _ = fs::remove_dir_all(&root);
    }
}
