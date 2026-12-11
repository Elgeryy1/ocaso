//! Starts larp.exe the way bin\launch.ps1 does (same switches, same environment, same logs),
//! with two additions: the sandbox profile's own data folder and its own mods.
//!
//! The cache folder is the same `<root>\cache` for both profiles: the shader and pipeline
//! cache is keyed by the translator and the game's exe, never by the data folder, so the
//! sandbox reuses every compiled pipeline and nothing is rebuilt or invalidated.

use crate::ini::read_options;
use crate::util::{err, hidden_command, larp_running, Paths, Profile, Res, TITLE_EXE};
use serde::Serialize;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

#[derive(Clone, Serialize)]
pub struct LaunchPlan {
    pub larp_exe: String,
    pub title: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub data_dir: String,
    pub cache_dir: String,
    pub log: String,
}

pub struct LaunchRequest {
    pub profile: Profile,
    pub series_s: bool,
    pub intro: bool,
    pub hdr: bool,
    /// "auto", "mnk" or "pad" (LARP_CONTROLS; auto leaves LarpCity's default).
    pub input: String,
    /// "auto", "xbox", "playstation" or "keys" (LARP_PROMPTS).
    pub prompts: String,
}

pub fn plan(paths: &Paths, req: &LaunchRequest) -> Res<LaunchPlan> {
    let game_dir = paths.game_dir()?;
    let title = game_dir.join(TITLE_EXE);
    if !title.is_file() {
        if let Some(d) = crate::util::missing_drive(&game_dir) {
            return Err(format!("el juego está en el disco {d} y ahora no lo encuentro: conéctalo o enciéndelo y vuelve a pulsar «jugar»"));
        }
        return Err(format!("no encuentro el juego en {}: dile a Ocaso dónde está en «ports», «configurar»", game_dir.display()));
    }
    let opts = read_options(paths);
    if !["30", "40", "60"].contains(&opts.frame_rate.as_str()) {
        return Err(format!("options.ini: frame_rate es 30, 40 o 60, no {}", opts.frame_rate));
    }
    let bin = paths.root.join("bin");
    let data_dir = paths.data_dir(req.profile);
    let cache_dir = paths.cache();
    let mut env = vec![
        ("LARP_CACHE_DIR".to_string(), cache_dir.to_string_lossy().into_owned()),
        ("LARP_DATA_DIR".to_string(), data_dir.to_string_lossy().into_owned()),
        ("LARP_FRAME_RATE".to_string(), opts.frame_rate.clone()),
        ("LARP_DLSS_PATH".to_string(), bin.join("dlss").to_string_lossy().into_owned()),
        ("LARP_FSR_PATH".to_string(), bin.join("fsr").to_string_lossy().into_owned()),
        ("LARP_DS_TRIGGERS".to_string(), "1".to_string()),
        ("LARP_PROMPTS".to_string(), if ["xbox", "playstation", "keys"].contains(&req.prompts.as_str()) { req.prompts.clone() } else { "auto".to_string() }),
        ("LARP_TRAINER".to_string(), "1".to_string()),
    ];
    if req.hdr {
        env.push(("LARP_HDR".to_string(), "1".to_string()));
    }
    if req.input == "mnk" || req.input == "pad" {
        env.push(("LARP_CONTROLS".to_string(), req.input.clone()));
    }
    // The co-op mod stays asleep unless LARP_MOD_PROFILE names the profile: it is what wakes its
    // network worker (port, status file, coop-mod.log). Only the co-op profile gets it.
    if paths.vodka {
        if matches!(req.profile, crate::util::Profile::Coop) {
            return Err("el co-op funciona con LarpCity: elige un LarpCity en «ports» para jugar en co-op".into());
        }
        let missing = crate::vodka::missing(&paths.root);
        if !missing.is_empty() {
            return Err(format!("a VODKA le faltan componentes ({}): en «ports», pulsa «configurar» en VODKA", missing.iter().map(|p| p.title).collect::<Vec<_>>().join(", ")));
        }
        if !paths.root.join("shader-replace").is_dir() {
            return Err("a VODKA le falta su carpeta shader-replace: vuelve a instalarlo desde «ports»".into());
        }
        // Its own switches replace LarpCity's: paths under VODKA's folder, its launcher's defaults.
        env.retain(|(k, _)| !matches!(k.as_str(), "LARP_DLSS_PATH" | "LARP_FSR_PATH" | "LARP_DS_TRIGGERS" | "LARP_TRAINER"));
        env.extend(crate::vodka::env(&paths.root, &game_dir));
    }
    if matches!(req.profile, crate::util::Profile::Coop) {
        env.push(("LARP_MOD_PROFILE".to_string(), "coop".to_string()));
        // Player 2 is a ped of their model, never the story's own Jason/Lucia: in chapters where
        // the story keeps a protagonist away its scripts hide that ped and Player 2 vanishes on foot.
        env.push(("LARP_COOP_STORY_PUPPET".to_string(), "0".to_string()));
    }
    let mut args = vec!["run".to_string(), title.to_string_lossy().into_owned(), "--execute".to_string()];
    if req.series_s {
        args.push("--console".into());
        args.push("series-s".into());
    } else if paths.vodka {
        // VODKA's own default is Series S: say Series X when that is what was chosen.
        args.push("--console".into());
        args.push("series-x".into());
    }
    if opts.stream_budget != "default" {
        args.push("--stream-budget".into());
        args.push(opts.stream_budget.clone());
    }
    args.push("--".into());
    if !req.intro {
        args.push("-skipToIIS".into());
    }
    Ok(LaunchPlan {
        larp_exe: paths.larp_exe().to_string_lossy().into_owned(),
        title: title.to_string_lossy().into_owned(),
        args,
        env,
        data_dir: data_dir.to_string_lossy().into_owned(),
        cache_dir: cache_dir.to_string_lossy().into_owned(),
        log: paths.logs().join("play.log").to_string_lossy().into_owned(),
    })
}

/// Spawns larp.exe; returns the child so the caller can wait on it in a thread. `new_cache`: the
/// player was told this LarpCity has no shader cache yet and chose to build one (a new install).
pub fn spawn(paths: &Paths, plan: &LaunchPlan, new_cache: bool) -> Res<std::process::Child> {
    if let Some(pid) = larp_running() {
        return Err(format!("el juego ya está en marcha (proceso {pid})"));
    }
    if !crate::util::cache_built(&paths.root) {
        // Never without asking: a missing cache can mean a wrong folder, and a first build takes
        // 30 to 60 minutes. The app asks first (cache_status) and passes new_cache.
        if !new_cache {
            return Err(format!("este LarpCity aún no tiene caché de shaders ({}): la primera partida la prepara y tarda 30 a 60 minutos", paths.cache().display()));
        }
        fs::create_dir_all(paths.cache()).map_err(err("crear la carpeta de la caché"))?;
    }
    fs::create_dir_all(paths.logs()).map_err(err("crear logs"))?;
    fs::create_dir_all(&plan.data_dir).map_err(err("crear la carpeta de datos"))?;
    let log = PathBuf::from(&plan.log);
    let out = File::create(&log).map_err(err("crear logs\\play.log"))?;
    let errf = File::create(log.with_extension("log.err")).map_err(err("crear logs\\play.log.err"))?;
    let mut cmd = hidden_command(&plan.larp_exe);
    for (k, _) in std::env::vars_os() {
        let ks = k.to_string_lossy();
        if ks.starts_with("LARP_") || ks.starts_with("DARNER_") {
            cmd.env_remove(&k);
        }
    }
    for (k, v) in &plan.env {
        cmd.env(k, v);
    }
    cmd.args(&plan.args).current_dir(&paths.root).stdout(out).stderr(errf);
    cmd.spawn().map_err(err(if paths.vodka { "arrancar vodka.exe" } else { "arrancar larp.exe" }))
}

/// What launch.ps1 does after the game ends: stderr goes after stdout in play.log.
pub fn finish_logs(paths: &Paths) {
    let log = paths.logs().join("play.log");
    let errp = log.with_extension("log.err");
    if let Ok(e) = fs::read(&errp) {
        if let Ok(mut f) = OpenOptions::new().append(true).open(&log) {
            let _ = f.write_all(&e);
            let _ = fs::remove_file(&errp);
        }
    }
}
