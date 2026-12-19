mod autotune;
mod bench;
mod cache_share;
mod console;
mod crash;
mod discord;
mod gh;
mod ini;
mod launch;
mod mods;
mod online;
mod perf;
mod photos;
mod power;
mod ports;
mod ps5;
mod vodka;
mod vodka_settings;
mod vodka_update;
mod runtimes;
mod hw_profiles;
mod shaders;
mod vodka_diag;
mod transfer;
mod saves;
mod setup;
mod selfup;
mod system;
mod tienda;
mod update;
mod util;
mod xbox;
mod xbox_app;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{Emitter, Manager, State};
use util::{LauncherConfig, Paths, Profile, Res};

struct AppState {
    app_dir: PathBuf,
    cfg: Mutex<LauncherConfig>,
    session: Mutex<Option<SessionStart>>,
    bench: bench::Shared,
    /// %LOCALAPPDATA%\\es.ocaso.launcher: backups of saves, downloaded helper tools.
    local_dir: PathBuf,
    discord: discord::Discord,
}

#[derive(Clone, Serialize, Deserialize)]
struct SessionStart {
    profile: String,
    console: String,
    started: String,
    started_ts: i64,
    mods: Vec<String>,
    /// Safe mode: this game runs with no mods at all.
    #[serde(default)]
    safe: bool,
}

/// The game Ocaso itself closed (a button the player pressed): its exit is not a crash.
static CLOSED_BY_OCASO: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

#[derive(Clone, Serialize, Deserialize)]
struct SessionRecord {
    profile: String,
    console: String,
    started: String,
    minutes: f64,
    exit_code: Option<i32>,
    avg_fps: f64,
    low_fps: f64,
    peak_vram: Option<u32>,
    warnings: usize,
    errors: usize,
    /// Highest GPU temperature seen while playing (NVIDIA only).
    #[serde(default)]
    gpu_temp_max: Option<f64>,
    #[serde(default)]
    safe: bool,
    /// Why it closed, when it was not the player (crash.rs).
    #[serde(default)]
    crash: Option<crash::Crash>,
    /// After a safe-mode game: what it says about the mods.
    #[serde(default)]
    verdict: Option<String>,
    /// Port and version, frame times, hitches, memory, frame limit, settings and the diagnosis
    /// of the adjustment after each game (autotune.rs).
    #[serde(default, flatten)]
    extra: autotune::SessionExtra,
}

fn paths(state: &State<AppState>) -> Res<Paths> {
    let root = state.cfg.lock().unwrap().larp_root.clone();
    if root.is_empty() {
        return Err("elige la carpeta de LarpCity (la que tiene bin\\larp.exe)".into());
    }
    Paths::new(&root)
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| format!("tarea interrumpida: {e}"))?
}

// ---------- state & config ----------

#[derive(Serialize)]
struct Overview {
    config: LauncherConfig,
    root_ok: bool,
    root_error: String,
    build_line: String,
    version: String,
    game_dir: String,
    running_pid: Option<u32>,
    session: Option<SessionStart>,
    sandbox_ready: bool,
    /// The port that jugar starts: "LarpCity" or "VODKA".
    port_name: String,
    /// Other ports in the list that already have their own sandbox (each port keeps its own).
    sandbox_elsewhere: Vec<String>,
    console_mode: bool,
    main_settings: bool,
    last_session: Option<SessionRecord>,
}

#[tauri::command]
async fn overview(state: State<'_, AppState>) -> Res<Overview> {
    let config = state.cfg.lock().unwrap().clone();
    let session = state.session.lock().unwrap().clone();
    let app_dir = state.app_dir.clone();
    blocking(move || {
        let mut o = Overview {
            config: config.clone(),
            root_ok: false,
            root_error: String::new(),
            build_line: String::new(),
            version: String::new(),
            game_dir: String::new(),
            running_pid: util::larp_running(),
            session,
            sandbox_ready: false,
            port_name: String::new(),
            sandbox_elsewhere: vec![],
            console_mode: console::is_console(),
            main_settings: false,
            last_session: read_sessions(&app_dir).into_iter().last(),
        };
        match Paths::new(&config.larp_root) {
            Ok(p) => {
                o.root_ok = true;
                let (line, _) = system::build_info(&p);
                o.version = system::version_of(&line);
                o.build_line = line;
                o.game_dir = p.game_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
                o.sandbox_ready = p.title_dir(Profile::Sandbox).is_dir();
                o.port_name = if p.vodka { "VODKA" } else { "LarpCity" }.to_string();
                o.sandbox_elsewhere = config
                    .ports
                    .iter()
                    .filter(|q| matches!(q.kind.as_str(), "larpcity" | "vodka") && std::path::Path::new(&q.root) != p.root.as_path())
                    .filter(|q| Paths::new(&q.root).map(|o| o.title_dir(Profile::Sandbox).is_dir()).unwrap_or(false))
                    .map(|q| if q.name.is_empty() { if q.kind == "vodka" { "VODKA".to_string() } else { "LarpCity".to_string() } } else { q.name.clone() })
                    .collect();
                o.main_settings = p.settings_ini(Profile::Main).is_file();
            }
            Err(e) => o.root_error = e,
        }
        Ok(o)
    })
    .await
}

#[derive(Deserialize)]
struct ConfigPatch {
    larp_root: Option<String>,
    console: Option<String>,
    hdr: Option<bool>,
    intro: Option<bool>,
    backup_before_launch: Option<bool>,
    keep_auto_backups: Option<u32>,
    shortcut_offered: Option<bool>,
    input: Option<String>,
    prompts: Option<String>,
    mode: Option<String>,
    onboarded: Option<bool>,
    laptop_mode: Option<bool>,
}

#[tauri::command]
async fn set_config(app: tauri::AppHandle, patch: ConfigPatch) -> Res<LauncherConfig> {
    // a new larp_root goes through ports::add (canonicalize, the process list): off the window's thread
    blocking(move || set_config_now(&app.state(), patch)).await
}

fn set_config_now(state: &State<AppState>, patch: ConfigPatch) -> Res<LauncherConfig> {
    let mut cfg = state.cfg.lock().unwrap();
    if let Some(r) = patch.larp_root {
        Paths::new(&r)?;
        let port = ports::add(&mut cfg, &r, None)?;
        ports::activate(&mut cfg, &port.id)?;
    }
    if let Some(m) = patch.mode {
        if m != "facil" && m != "experto" {
            return Err("el modo es facil o experto".into());
        }
        cfg.mode = m;
    }
    if let Some(v) = patch.onboarded { cfg.onboarded = v; }
    if let Some(v) = patch.laptop_mode { cfg.laptop_mode = v; }
    if let Some(c) = patch.console {
        if c != "x" && c != "s" {
            return Err("la consola es x o s".into());
        }
        cfg.console = c;
    }
    if let Some(v) = patch.hdr { cfg.hdr = v; }
    if let Some(v) = patch.intro { cfg.intro = v; }
    if let Some(v) = patch.backup_before_launch { cfg.backup_before_launch = v; }
    if let Some(v) = patch.keep_auto_backups { cfg.keep_auto_backups = v.clamp(1, 100); }
    if let Some(v) = patch.shortcut_offered { cfg.shortcut_offered = v; }
    if let Some(v) = patch.input {
        if !["auto", "mnk", "pad"].contains(&v.as_str()) {
            return Err("el modo de control es auto, mnk o pad".into());
        }
        cfg.input = v;
    }
    if let Some(v) = patch.prompts {
        if !["auto", "xbox", "playstation", "keys"].contains(&v.as_str()) {
            return Err("los iconos son auto, xbox, playstation o keys".into());
        }
        cfg.prompts = v;
    }
    util::save_config(&state.app_dir, &cfg)?;
    Ok(cfg.clone())
}

// ---------- launch ----------

#[tauri::command]
async fn launch_plan(state: State<'_, AppState>, profile: String) -> Res<launch::LaunchPlan> {
    let p = paths(&state)?;
    let cfg = state.cfg.lock().unwrap().clone();
    let req = launch::LaunchRequest { profile: Profile::parse(&profile)?, series_s: cfg.console == "s", intro: cfg.intro, hdr: cfg.hdr, input: cfg.input.clone(), prompts: cfg.prompts.clone() };
    // VODKA's plan hashes its runtime DLLs: off the window's thread
    blocking(move || launch::plan(&p, &req)).await
}

#[derive(Serialize)]
struct LaunchResult {
    pid: u32,
    backup: Option<String>,
    mods: Vec<String>,
    /// What laptop mode did (battery: performance preset; charger: your values back).
    power: Option<String>,
}

#[derive(Serialize)]
struct OtherCache {
    id: String,
    name: String,
    files: u64,
}

#[derive(Serialize)]
struct CacheStatus {
    name: String,
    has_cache: bool,
    /// Another LarpCity on the list that already has its shader cache built (the fullest one).
    other: Option<OtherCache>,
}

/// Asked before every launch: does the LarpCity to play have its shader cache, and does another?
#[tauri::command]
async fn cache_status(state: State<'_, AppState>) -> Res<CacheStatus> {
    let cfg = state.cfg.lock().unwrap().clone();
    let p = paths(&state)?;
    blocking(move || {
        let name = cfg.ports.iter().find(|q| q.id == cfg.active_port).map(|q| q.name.clone()).unwrap_or_else(|| "LarpCity".into());
        let has_cache = util::cache_built(&p.root);
        let other = if has_cache {
            None
        } else {
            cfg.ports
                .iter()
                .filter(|q| matches!(q.kind.as_str(), "larpcity" | "vodka") && q.id != cfg.active_port && util::is_game_root(std::path::Path::new(&q.root)))
                .filter_map(|q| {
                    let files = util::count_files(&std::path::Path::new(&q.root).join("cache").join("pipelines"));
                    (files > 0).then(|| OtherCache { id: q.id.clone(), name: q.name.clone(), files })
                })
                .max_by_key(|o| o.files)
        };
        Ok(CacheStatus { name, has_cache, other })
    })
    .await
}

#[tauri::command]
async fn play(app: tauri::AppHandle, state: State<'_, AppState>, profile: String, new_cache: Option<bool>, safe: Option<bool>) -> Res<LaunchResult> {
    let p = paths(&state)?;
    let prof = Profile::parse(&profile)?;
    let safe = safe.unwrap_or(false);
    if prof == Profile::Coop {
        return Err("el co-op de dos jugadores ya no está en Ocaso: para jugar con otros, ve a «online»".into());
    }
    {
        // what an earlier safe-mode game set aside goes back first
        util::ensure_no_port_running("jugar")?;
        let p2 = paths(&state)?;
        blocking(move || crash::restore(&p2)).await?;
    }
    let cfg = state.cfg.lock().unwrap().clone();
    if prof == Profile::Sandbox && !p.title_dir(Profile::Sandbox).is_dir() {
        return Err("prepara primero el perfil sandbox".into());
    }
    let (power_note, battery_s) = {
        util::ensure_no_port_running("jugar")?;
        let mut next = cfg.clone();
        let p2 = Paths::new(&cfg.larp_root)?;
        let r = blocking(move || power::before_launch(&p2, prof, &mut next).map(|r| (r, next))).await;
        match r {
            Ok((r, next)) => {
                let mut live = state.cfg.lock().unwrap();
                live.laptop_saved = next.laptop_saved;
                let _ = util::save_config(&state.app_dir, &live);
                r
            }
            // Laptop mode never stops a launch: the game starts with the settings it has.
            Err(e) => (Some(format!("El modo portátil no pudo cambiar los gráficos ({e}); juegas con tu configuración.")), false),
        }
    };
    let req = launch::LaunchRequest { profile: prof, series_s: cfg.console == "s" || battery_s, intro: cfg.intro, hdr: cfg.hdr, input: cfg.input.clone(), prompts: cfg.prompts.clone() };
    // VODKA's plan hashes its runtime DLLs (~160 MB the first time): not on an async worker
    let (p, plan) = blocking(move || launch::plan(&p, &req).map(|plan| (p, plan))).await?;
    let (backup, loaded, backup_warn) = {
        let p2 = Paths::new(&cfg.larp_root)?;
        let keep = cfg.keep_auto_backups;
        let do_backup = cfg.backup_before_launch;
        blocking(move || {
            util::ensure_no_port_running("jugar")?;
            // A backup that fails (full disk, a save file another program holds) never stops the
            // game: the player is told instead. saves::backup leaves nothing half-written behind.
            let (b, warn) = match do_backup.then(|| saves::backup(&p2, prof, "antes-de-jugar", true, keep)) {
                Some(Ok(x)) => (x.map(|b| b.name), None),
                Some(Err(e)) => (None, Some(format!("No se pudo hacer la copia de tus partidas antes de jugar ({e}); juegas igual."))),
                None => (None, None),
            };
            let mut m = if safe { mods::sync_none(&p2)? } else { mods::sync(&p2, prof)? };
            if safe {
                crash::set_aside(&p2)?;
            } else {
                // the store's files beside the exe load too: they count as mods in
                for i in tienda::installed(&p2).into_iter().filter(|i| !i.placed.is_empty()) {
                    if !m.contains(&i.name) {
                        m.push(i.name);
                    }
                }
            }
            Ok((b, m, warn))
        })
        .await?
    };
    // VODKA, like its own launcher does before every game: NVIDIA's shader-heap profile for
    // vodka.exe (Windows asks once if it needs administrator rights).
    let mut power_note = match (power_note, backup_warn) {
        (Some(a), Some(w)) => Some(format!("{w} {a}")),
        (a, w) => w.or(a),
    };
    if p.vodka {
        let (exe, root) = (p.larp_exe(), p.root.clone());
        if let Some(n) = blocking(move || Ok(vodka::nvprofile(&exe, &root))).await? {
            power_note = Some(power_note.map(|x| format!("{x} {n}")).unwrap_or(n));
        }
    }
    let mut child = launch::spawn(&p, &plan, new_cache.unwrap_or(false))?;
    let pid = child.id();
    let now = chrono::Local::now();
    let start = SessionStart {
        profile: profile.clone(),
        console: cfg.console.clone(),
        started: now.format("%d/%m/%Y %H:%M").to_string(),
        started_ts: now.timestamp(),
        mods: loaded.clone(),
        safe,
    };
    *state.session.lock().unwrap() = Some(start.clone());
    let _ = app.emit("game-started", &start);
    let alive = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    // GPU temperature: a warning when it stays too high, the peak kept for the session record
    // (the thread is joined when the game ends: it answers within a second).
    let gpu_watch = {
        let (alive, app3) = (alive.clone(), app.clone());
        let every = power::watch_every(cfg.laptop_mode);
        std::thread::spawn(move || {
            power::watch(|| alive.load(std::sync::atomic::Ordering::Relaxed), every, |t| {
                let _ = app3.emit("gpu-hot", t);
            })
        })
    };
    // Discord: what is being played.
    {
        let port_name = cfg.ports.iter().find(|p| p.id == cfg.active_port).map(|p| p.name.clone()).unwrap_or_else(|| "LarpCity".into());
        let what = match prof { Profile::Main => "Historia", Profile::Sandbox => "Sandbox", Profile::Coop => "Online" }.to_string();
        let (alive, app3) = (alive.clone(), app.clone());
        let ts = start.started_ts;
        std::thread::spawn(move || {
            let mut last = None;
            while alive.load(std::sync::atomic::Ordering::Relaxed) {
                let a = discord::activity(&port_name, &what, ts, None);
                if last.as_ref() != Some(&a) {
                    app3.state::<AppState>().discord.set(Some(a.clone()));
                    last = Some(a);
                }
                std::thread::sleep(std::time::Duration::from_secs(10));
            }
            app3.state::<AppState>().discord.set(None);
        });
    }
    let app2 = app.clone();
    let root = cfg.larp_root.clone();
    // For the time played and the adjustment after the game (autotune.rs).
    let port_info = cfg.ports.iter().find(|q| q.id == cfg.active_port).map(|q| (q.name.clone(), q.version.clone())).unwrap_or_else(|| ("LarpCity".into(), String::new()));
    let day = now.format("%Y-%m-%d").to_string();
    let keep_after = cfg.keep_auto_backups;
    std::thread::spawn(move || {
        let code = child.wait().ok().and_then(|s| s.code());
        alive.store(false, std::sync::atomic::Ordering::Relaxed);
        let closed_by_ocaso = CLOSED_BY_OCASO.swap(0, std::sync::atomic::Ordering::SeqCst) == pid;
        std::thread::sleep(std::time::Duration::from_millis(200));
        if let Ok(p) = Paths::new(&root) {
            launch::finish_logs(&p);
            if start.safe {
                let _ = crash::restore(&p);
            }
            let rep = perf::report(&p);
            let seconds = chrono::Local::now().timestamp() - start.started_ts;
            let gpu_temp_max = gpu_watch.join().ok().flatten();
            let fault = if start.safe { None } else { crash::vise_fault(&p, start.started_ts, &start.mods) };
            let crashed = crash::explain(&crash::Ended { code, seconds, report: &rep, mods: &start.mods, safe: start.safe, closed_by_ocaso, vodka: p.vodka, gpu_temp_max, mod_fault: fault.as_ref() });
            let before = read_sessions(&app2.state::<AppState>().app_dir).into_iter().last();
            let verdict = if start.safe { crash::verdict(crashed.is_none(), before.as_ref().and_then(|b| b.crash.as_ref())) } else { None };
            let minutes = (seconds as f64 / 60.0 * 10.0).round() / 10.0;
            let (extra, figures) = autotune::session_extra(&p, prof, &rep, (&port_info.0, &port_info.1), minutes, crashed.is_some(), start.safe, before.as_ref().map(|b| &b.extra));
            let rec = SessionRecord {
                profile: start.profile.clone(),
                console: start.console.clone(),
                started: start.started.clone(),
                minutes: ((chrono::Local::now().timestamp() - start.started_ts) as f64 / 60.0 * 10.0).round() / 10.0,
                exit_code: code,
                avg_fps: (rep.summary.avg_fps * 10.0).round() / 10.0,
                low_fps: (rep.summary.low_fps * 10.0).round() / 10.0,
                peak_vram: rep.summary.peak_vram,
                warnings: rep.warnings.len(),
                errors: rep.errors.len(),
                gpu_temp_max,
                safe: start.safe,
                crash: crashed,
                verdict,
                extra,
            };
            let st = app2.state::<AppState>();
            append_session(&st.app_dir, &rec);
            autotune::add_playtime(&st.app_dir, &day, &port_info.0, &port_info.1, rec.minutes);
            // With a cloud folder chosen, what was just played goes there too (the copy before
            // playing only holds the saves from before the game).
            if saves::cloud_enabled() {
                if let Err(e) = saves::backup(&p, prof, "despues-de-jugar", true, keep_after) {
                    eprintln!("copia de después de jugar: {e}");
                }
            }
            if let Some(proposal) = autotune::after_game(&st.app_dir, &p, prof, &rec.extra, &figures) {
                let _ = app2.emit("autotune-proposal", &proposal);
            }
            *st.session.lock().unwrap() = None;
            let _ = app2.emit("game-exited", &rec);
            if console::is_console() {
                // Back to the console screen, with the pad, once the game is gone.
                if let Some(w) = app2.get_webview_window("main") {
                    let _ = w.set_fullscreen(true);
                    let _ = w.unminimize();
                    let _ = w.set_focus();
                }
            }
        }
    });
    Ok(LaunchResult { pid, backup, mods: loaded, power: power_note })
}

fn sessions_path(app_dir: &PathBuf) -> PathBuf {
    app_dir.join("sessions.json")
}
fn read_sessions(app_dir: &PathBuf) -> Vec<SessionRecord> {
    std::fs::read_to_string(sessions_path(app_dir)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}
fn append_session(app_dir: &PathBuf, rec: &SessionRecord) {
    let mut v = read_sessions(app_dir);
    v.push(rec.clone());
    if v.len() > 50 {
        v.drain(0..v.len() - 50);
    }
    let _ = std::fs::create_dir_all(app_dir);
    let _ = std::fs::write(sessions_path(app_dir), serde_json::to_string_pretty(&v).unwrap());
}

#[tauri::command]
fn sessions(state: State<AppState>) -> Vec<SessionRecord> {
    read_sessions(&state.app_dir)
}

// ---------- settings ----------

#[tauri::command]
async fn get_settings(state: State<'_, AppState>, profile: String) -> Res<Vec<ini::IniOption>> {
    let p = paths(&state)?;
    let prof = Profile::parse(&profile)?;
    blocking(move || ini::read_settings(&p, prof)).await
}

#[tauri::command]
async fn set_settings(state: State<'_, AppState>, profile: String, changes: HashMap<String, String>) -> Res<usize> {
    let p = paths(&state)?;
    let prof = Profile::parse(&profile)?;
    blocking(move || ini::write_settings(&p, prof, changes)).await
}

#[tauri::command]
fn get_options(state: State<AppState>) -> Res<ini::LaunchOptions> {
    Ok(ini::read_options(&paths(&state)?))
}

#[tauri::command]
fn set_options(state: State<AppState>, frame_rate: String, stream_budget: String) -> Res<()> {
    ini::write_options(&paths(&state)?, &frame_rate, &stream_budget)
}

#[tauri::command]
fn get_controls(state: State<AppState>) -> Res<Vec<(String, String)>> {
    ini::read_controls(&paths(&state)?)
}

#[tauri::command]
fn set_controls(state: State<AppState>, changes: HashMap<String, String>) -> Res<()> {
    ini::write_controls(&paths(&state)?, changes)
}

// ---------- saves ----------

#[tauri::command]
async fn list_slots(state: State<'_, AppState>, profile: String) -> Res<Vec<saves::Slot>> {
    let p = paths(&state)?;
    let prof = Profile::parse(&profile)?;
    blocking(move || Ok(saves::list_slots(&p, prof))).await
}

#[tauri::command]
async fn list_backups(state: State<'_, AppState>, profile: String) -> Res<Vec<saves::Backup>> {
    let p = paths(&state)?;
    let prof = Profile::parse(&profile)?;
    blocking(move || Ok(saves::list_backups(&p, prof))).await
}

#[tauri::command]
async fn backup_now(state: State<'_, AppState>, profile: String, label: String) -> Res<Option<saves::Backup>> {
    let p = paths(&state)?;
    let prof = Profile::parse(&profile)?;
    let keep = state.cfg.lock().unwrap().keep_auto_backups;
    blocking(move || saves::backup(&p, prof, &label, false, keep)).await
}

#[tauri::command]
async fn restore_backup(state: State<'_, AppState>, profile: String, file: String) -> Res<String> {
    let p = paths(&state)?;
    let prof = Profile::parse(&profile)?;
    let keep = state.cfg.lock().unwrap().keep_auto_backups;
    blocking(move || saves::restore(&p, prof, &file, keep)).await
}

#[tauri::command]
async fn inspect_import(path: String) -> Res<saves::ImportPreview> {
    blocking(move || saves::inspect_import(&path)).await
}

#[tauri::command]
async fn import_saves(state: State<'_, AppState>, profile: String, path: String) -> Res<String> {
    let p = paths(&state)?;
    let prof = Profile::parse(&profile)?;
    let keep = state.cfg.lock().unwrap().keep_auto_backups;
    blocking(move || saves::import_saves(&p, prof, &path, keep)).await
}

#[tauri::command]
async fn delete_backup(state: State<'_, AppState>, profile: String, file: String) -> Res<()> {
    let p = paths(&state)?;
    let prof = Profile::parse(&profile)?;
    blocking(move || saves::delete_backup(&p, prof, &file)).await
}

#[tauri::command]
fn bench_start(app: tauri::AppHandle, state: State<AppState>, label: String, seconds: u32) -> Res<()> {
    let Some(process) = util::any_port_running() else {
        return Err("abre antes el juego y ponte donde quieras medir".into());
    };
    {
        let mut st = state.bench.lock().unwrap();
        if st.running {
            return Err("ya hay un benchmark en marcha".into());
        }
        *st = bench::BenchStatus { running: true, elapsed: 0, total: seconds.clamp(20, 600), label: label.clone(), last: None, error: None };
    }
    let cfg = state.cfg.lock().unwrap().clone();
    let session = state.session.lock().unwrap().clone();
    let req = bench::Request {
        paths: Paths::new(&cfg.larp_root)?,
        app_dir: state.app_dir.clone(),
        presentmon: app.path().resource_dir().map(|d| d.join("presentmon").join("PresentMon.exe")).unwrap_or_default(),
        label: label.trim().chars().take(60).collect(),
        seconds: seconds.clamp(20, 600),
        console: if console::is_console() { "consola".into() } else { "normal".into() },
        profile: session.map(|s| s.profile.to_string()).unwrap_or_default(),
        port: match process.as_str() {
            "darner.exe" => "Darner".into(),
            "victory.exe" => "ReVIctory".into(),
            "vodka.exe" => "VODKA".into(),
            _ => cfg.ports.iter().find(|p| p.id == cfg.active_port).map(|p| p.name.clone()).unwrap_or_else(|| "LarpCity".into()),
        },
        process,
    };
    let shared = state.bench.clone();
    std::thread::spawn(move || bench::run(req, shared));
    Ok(())
}

#[tauri::command]
fn bench_status(state: State<AppState>) -> bench::BenchStatus {
    state.bench.lock().unwrap().clone()
}

#[tauri::command]
async fn bench_list(state: State<'_, AppState>) -> Res<Vec<bench::BenchResult>> {
    let d = state.app_dir.clone();
    blocking(move || Ok(bench::list(&d))).await
}

#[tauri::command]
fn bench_delete(state: State<AppState>, file: String) -> Res<()> {
    bench::delete(&state.app_dir, &file)
}

#[tauri::command]
async fn power(action: String) -> Res<()> {
    blocking(move || console::power(&action)).await
}

fn console_resources(app: &tauri::AppHandle) -> std::path::PathBuf {
    app.path().resource_dir().map(|d| d.join("console")).unwrap_or_default()
}

/// Polled every few seconds by «ajustes»: reg.exe runs off the window's thread.
#[tauri::command]
async fn console_setup_status(app: tauri::AppHandle) -> Res<console::ConsoleSetup> {
    let res = console_resources(&app);
    blocking(move || Ok(console::setup_status(&res))).await
}

/// Waits for the answer to Windows' permission prompt: never on the window's thread.
#[tauri::command]
async fn console_setup(app: tauri::AppHandle, action: String, performance: Option<String>) -> Res<()> {
    blocking(move || console_setup_now(&app, &app.state(), action, performance)).await
}

fn console_setup_now(app: &tauri::AppHandle, state: &State<AppState>, action: String, performance: Option<String>) -> Res<()> {
    if console::is_console() {
        return Err("esto se hace desde tu cuenta normal de Windows".into());
    }
    let res = console_resources(app);
    let src = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())).ok_or("no encuentro la carpeta del launcher")?;
    let src_s = src.to_string_lossy().into_owned();
    let conf = util::config_path(&state.app_dir).to_string_lossy().into_owned();
    match action.as_str() {
        "install" => {
            let cfg = state.cfg.lock().unwrap().clone();
            let p = Paths::new(&cfg.larp_root)?;
            let game = p.game_dir().map(|g| g.to_string_lossy().into_owned()).unwrap_or_default();
            console::run_elevated(&res.join("instalar-modo-consola.ps1"), &[("LarpRoot", cfg.larp_root.clone()), ("SourceDir", src_s), ("SourceConfig", conf), ("GameDir", game)])
        }
        "reboot" => {
            if util::larp_running().is_some() {
                return Err("cierra antes el juego".into());
            }
            if !console::setup_status(&res).installed {
                return Err("primero instala el modo consola".into());
            }
            let perf = performance.filter(|p| ["turbo", "equilibrado", "silencioso"].contains(&p.as_str())).unwrap_or_default();
            console::run_elevated(&res.join("reiniciar-en-modo-consola.ps1"), &[("SourceDir", src_s), ("SourceConfig", conf), ("Performance", perf)])
        }
        "remove" => console::run_elevated(&res.join("quitar-modo-consola.ps1"), &[]),
        _ => Err("acción desconocida".into()),
    }
}

#[tauri::command]
async fn ghelper_status() -> Res<console::GHelper> {
    blocking(|| Ok(console::ghelper_status())).await
}

#[tauri::command]
fn quit_console(app: tauri::AppHandle) {
    // Exit code 0 tells the console supervisor to sign out instead of restarting the launcher.
    app.exit(0);
}

#[tauri::command]
async fn cache_export(app: tauri::AppHandle, state: State<'_, AppState>, dest: String) -> Res<String> {
    let p = paths(&state)?;
    blocking(move || cache_share::export(&p, std::path::Path::new(&dest), |pr| { let _ = app.emit("cache-progress", pr); })).await
}

#[tauri::command]
async fn cache_inspect(state: State<'_, AppState>, folder: String) -> Res<cache_share::ImportPreview> {
    let p = paths(&state)?;
    blocking(move || cache_share::inspect(&p, std::path::Path::new(&folder))).await
}

#[tauri::command]
async fn cache_import(app: tauri::AppHandle, state: State<'_, AppState>, folder: String) -> Res<String> {
    let p = paths(&state)?;
    blocking(move || cache_share::import(&p, std::path::Path::new(&folder), |pr| { let _ = app.emit("cache-progress", pr); })).await
}

#[derive(Clone, Serialize)]
struct OnlineProgress {
    id: String,
    done: u64,
    total: u64,
}

#[tauri::command]
async fn online_state(state: State<'_, AppState>) -> Res<online::OnlineState> {
    let base = state.local_dir.clone();
    let cfg = state.cfg.lock().unwrap().clone();
    blocking(move || Ok(online::state(&base, Paths::new(&cfg.larp_root).ok().as_ref(), &cfg.online_name))).await
}

#[tauri::command]
async fn online_install(app: tauri::AppHandle, state: State<'_, AppState>, id: String) -> Res<String> {
    let base = state.local_dir.clone();
    blocking(move || {
        online::install(&base, &id, |done, total| {
            let _ = app.emit("online-progress", OnlineProgress { id: id.clone(), done, total });
        })
    })
    .await
}

#[tauri::command]
async fn online_open(state: State<'_, AppState>, id: String) -> Res<String> {
    let base = state.local_dir.clone();
    let cfg = state.cfg.lock().unwrap().clone();
    let p = paths(&state)?;
    blocking(move || online::open(&base, &p, &id, &cfg.online_name)).await
}

#[tauri::command]
fn online_set_name(state: State<AppState>, name: String) -> Res<String> {
    let mut cfg = state.cfg.lock().unwrap();
    cfg.online_name = online::clean_name(&name);
    util::save_config(&state.app_dir, &cfg)?;
    Ok(cfg.online_name.clone())
}

#[tauri::command]
async fn init_sandbox(state: State<'_, AppState>, copy_saves: bool) -> Res<String> {
    let p = paths(&state)?;
    blocking(move || saves::init_sandbox(&p, copy_saves)).await
}

// ---------- mods ----------

#[tauri::command]
async fn mods_state(state: State<'_, AppState>) -> Res<mods::ModsState> {
    let p = paths(&state)?;
    blocking(move || Ok(mods::state(&p))).await
}

#[tauri::command]
async fn mods_add(state: State<'_, AppState>, sources: Vec<String>, name: Option<String>) -> Res<mods::ModInfo> {
    let p = paths(&state)?;
    blocking(move || mods::add(&p, sources, name)).await
}

#[tauri::command]
async fn mods_remove(state: State<'_, AppState>, id: String) -> Res<()> {
    let p = paths(&state)?;
    blocking(move || mods::remove(&p, &id)).await
}

#[tauri::command]
fn mods_toggle(state: State<AppState>, id: String, profile: String, on: bool) -> Res<()> {
    mods::set_enabled(&paths(&state)?, &id, Profile::parse(&profile)?, on)
}

// ---------- mod store ----------

fn active_port_name(state: &State<AppState>) -> String {
    let c = state.cfg.lock().unwrap();
    c.ports.iter().find(|p| p.id == c.active_port).map(|p| p.name.clone()).unwrap_or_else(|| "LarpCity".into())
}

/// The store, filtered to the port being played; the catalogue is read live from GitHub.
#[tauri::command]
async fn shop(state: State<'_, AppState>) -> Res<tienda::Shop> {
    let p = paths(&state)?;
    let name = active_port_name(&state);
    blocking(move || Ok(tienda::shop(&p, &name, tienda::fetch_catalog()))).await
}

#[tauri::command]
async fn shop_install(app: tauri::AppHandle, state: State<'_, AppState>, id: String, version: Option<String>) -> Res<String> {
    let p = paths(&state)?;
    blocking(move || {
        let c = tienda::fetch_catalog()?;
        let e = c.mods.into_iter().find(|e| e.id == id).ok_or("ese mod ya no está en la tienda")?;
        tienda::install_version(&p, &e, version.as_deref(), move |done, total, stage| {
            let _ = app.emit("shop-progress", (done, total, stage.to_string()));
        })
    })
    .await
}

#[tauri::command]
async fn shop_remove(state: State<'_, AppState>, id: String) -> Res<String> {
    let p = paths(&state)?;
    blocking(move || tienda::remove(&p, &id)).await
}

/// What installing these mods (or a pack) takes, dependencies first, for the player to say yes.
#[tauri::command]
async fn shop_plan(state: State<'_, AppState>, ids: Vec<String>) -> Res<Vec<String>> {
    let p = paths(&state)?;
    blocking(move || {
        let c = tienda::fetch_catalog()?;
        let kind = if p.vodka { "vodka" } else { "larpcity" };
        tienda::plan(&c.mods, kind, &tienda::installed(&p), &ids)
    })
    .await
}

#[tauri::command]
async fn shop_history(state: State<'_, AppState>) -> Res<Vec<tienda::History>> {
    let p = paths(&state)?;
    blocking(move || Ok(tienda::history(&p))).await
}

/// A mod's picture from its GitHub, as a data: URL (the page itself never loads outside images).
#[tauri::command]
async fn shop_image(state: State<'_, AppState>, page: String, url: String) -> Res<String> {
    let cache = state.local_dir.join("tienda-imagenes");
    blocking(move || tienda::image(&cache, &page, &url)).await
}

// ---------- system / performance / diagnostics ----------

#[tauri::command]
async fn hardware() -> Res<system::Hardware> {
    blocking(|| Ok(system::hardware())).await
}

#[tauri::command]
async fn heavy_processes() -> Res<Vec<system::HeavyProcess>> {
    blocking(|| Ok(system::heavy_processes(10))).await
}

#[tauri::command]
async fn end_process(pid: u32) -> Res<()> {
    blocking(move || {
        if util::larp_running() == Some(pid) {
            CLOSED_BY_OCASO.store(pid, std::sync::atomic::Ordering::SeqCst);
        }
        system::end_process(pid)
    })
    .await
}

/// `lite`: what «jugar» polls while the game runs (summary, last sample, last pacing line).
#[tauri::command]
async fn perf_report(state: State<'_, AppState>, lite: Option<bool>) -> Res<perf::LogReport> {
    let p = paths(&state)?;
    blocking(move || {
        let r = perf::report(&p);
        Ok(if lite.unwrap_or(false) { perf::lite(r) } else { r })
    })
    .await
}

#[tauri::command]
async fn diagnose(state: State<'_, AppState>, deep: bool) -> Res<Vec<system::Check>> {
    let p = paths(&state)?;
    blocking(move || Ok(system::diagnose(&p, deep))).await
}

#[tauri::command]
async fn pipeline_count(state: State<'_, AppState>) -> Res<u64> {
    let p = paths(&state)?;
    blocking(move || Ok(system::pipeline_count(&p))).await
}

#[tauri::command]
async fn zip_logs(state: State<'_, AppState>) -> Res<String> {
    let p = paths(&state)?;
    blocking(move || system::zip_logs(&p)).await
}

#[tauri::command]
async fn nv_profile(state: State<'_, AppState>) -> Res<()> {
    let p = paths(&state)?;
    blocking(move || system::nv_profile(&p)).await
}

#[tauri::command]
async fn create_shortcut(state: State<'_, AppState>) -> Res<String> {
    // PowerShell takes a second or two
    let r = blocking(system::create_shortcut).await?;
    let mut cfg = state.cfg.lock().unwrap();
    cfg.shortcut_offered = true;
    let _ = util::save_config(&state.app_dir, &cfg);
    Ok(r)
}

#[tauri::command]
fn open_folder(state: State<AppState>, which: String) -> Res<()> {
    if console::is_console() {
        // No explorer in the console account: opening one would start a desktop shell.
        return Err("en modo consola no se abren carpetas; hazlo desde tu cuenta normal".into());
    }
    let p = paths(&state)?;
    let target = match which.as_str() {
        "root" => p.root.clone(),
        "logs" => p.logs(),
        "saves-main" => p.saves_dir(Profile::Main),
        "saves-sandbox" => p.saves_dir(Profile::Sandbox),
        "backups" => p.backups(),
        "mods" => p.root.join("mods"),
        "mod-library" => p.enhanced().join("mods"),
        "game" => p.game_dir()?,
        _ => return Err("carpeta desconocida".into()),
    };
    std::fs::create_dir_all(&target).ok();
    util::hidden_command("explorer.exe").arg(&target).spawn().map_err(util::err("abrir el explorador"))?;
    Ok(())
}

// ---------- updater ----------

#[tauri::command]
async fn update_check(state: State<'_, AppState>) -> Res<update::UpdateInfo> {
    let p = paths(&state)?;
    blocking(move || update::check(&p)).await
}

#[tauri::command]
async fn update_install(app: tauri::AppHandle, state: State<'_, AppState>) -> Res<String> {
    let p = paths(&state)?;
    let app2 = app.clone();
    let new_root = blocking(move || {
        let info = update::check(&p)?;
        if !info.newer {
            return Err("ya tienes la última versión estable".into());
        }
        update::install(&p, &info, |done, total, stage| {
            let _ = app2.emit("update-progress", (done, total, stage.to_string()));
        })
    })
    .await?;
    let new = new_root.to_string_lossy().into_owned();
    let mut cfg = state.cfg.lock().unwrap();
    let port = ports::add(&mut cfg, &new, None)?;
    ports::activate(&mut cfg, &port.id)?;
    util::save_config(&state.app_dir, &cfg)?;
    Ok(new)
}

// ---------- Ocaso's own versions (selfup.rs) ----------

#[derive(Serialize)]
struct OcasoVersions {
    current: String,
    channel: String,
    releases: Vec<selfup::Release>,
}

#[tauri::command]
async fn ocaso_versions(app: tauri::AppHandle, state: State<'_, AppState>) -> Res<OcasoVersions> {
    let channel = state.cfg.lock().unwrap().channel.clone();
    let current = app.package_info().version.to_string();
    let releases = blocking(selfup::releases).await?;
    Ok(OcasoVersions { current, channel, releases })
}

/// The update to offer for the chosen channel, if any (newer than what runs).
#[tauri::command]
async fn ocaso_check(app: tauri::AppHandle, state: State<'_, AppState>) -> Res<Option<selfup::Release>> {
    let channel = state.cfg.lock().unwrap().channel.clone();
    let current = app.package_info().version.to_string();
    let list = blocking(selfup::releases).await?;
    Ok(selfup::offer(&list, &channel, &current).cloned())
}

#[tauri::command]
fn ocaso_set_channel(state: State<AppState>, channel: String) -> Res<()> {
    if channel != "estable" && channel != "beta" {
        return Err("el canal es «estable» o «beta»".into());
    }
    let mut cfg = state.cfg.lock().unwrap();
    cfg.channel = channel;
    util::save_config(&state.app_dir, &cfg)
}

/// Installs exactly that version of Ocaso (newer or older), checked with Ocaso's key, and restarts.
#[tauri::command]
async fn ocaso_install(app: tauri::AppHandle, version: String) -> Res<()> {
    use tauri_plugin_updater::UpdaterExt;
    util::ensure_no_port_running("cambiar de versión de Ocaso")?;
    let url: tauri::Url = selfup::manifest_url(&version)?.parse().map_err(util::err("leer la dirección"))?;
    let wanted = version.clone();
    let updater = app
        .updater_builder()
        .endpoints(vec![url])
        .map_err(|e| e.to_string())?
        .version_comparator(move |current, remote| remote.version.to_string() == wanted && remote.version != current)
        .build()
        .map_err(|e| e.to_string())?;
    let update = updater.check().await.map_err(|e| format!("no se pudo leer la versión {version}: {e}"))?.ok_or_else(|| format!("ya tienes la {version}"))?;
    let app2 = app.clone();
    let mut done = 0u64;
    update
        .download_and_install(
            move |chunk, total| {
                done += chunk as u64;
                let _ = app2.emit("ocaso-progress", (done, total.unwrap_or(0)));
            },
            || {},
        )
        .await
        .map_err(|e| format!("no se pudo instalar la {version}: {e}"))?;
    app.restart();
}

// ---------- ports ----------

#[derive(Serialize)]
struct PortsState {
    ports: Vec<ports::PortView>,
    kinds: Vec<ports::PortKind>,
    active: String,
    /// After an install: the new port's id, and what Ocaso already set up in it.
    installed: String,
    carried: Vec<String>,
}

fn ports_state(cfg: &LauncherConfig) -> PortsState {
    PortsState { ports: ports::view(cfg), kinds: ports::KINDS.to_vec(), active: cfg.active_port.clone(), installed: String::new(), carried: vec![] }
}

#[tauri::command]
async fn ports_list(state: State<'_, AppState>) -> Res<PortsState> {
    let cfg = state.cfg.lock().unwrap().clone();
    blocking(move || Ok(ports_state(&cfg))).await
}

/// Changes the list under the lock, saves it and answers with the new state.
fn ports_change(state: &State<AppState>, f: impl FnOnce(&mut LauncherConfig) -> Res<()>) -> Res<PortsState> {
    if util::larp_running().is_some() {
        return Err("cierra el juego antes de cambiar de port".into());
    }
    let mut cfg = state.cfg.lock().unwrap();
    let mut next = cfg.clone();
    f(&mut next)?;
    util::save_config(&state.app_dir, &next)?;
    *cfg = next;
    Ok(ports_state(&cfg))
}

// These go through the process list and canonicalize every port (a sleeping NAS can take
// seconds): off the window's thread.
#[tauri::command]
async fn ports_add(app: tauri::AppHandle, folder: String, name: Option<String>) -> Res<PortsState> {
    blocking(move || ports_change(&app.state(), |c| ports::add(c, &folder, name).map(|_| ()))).await
}

#[tauri::command]
async fn ports_activate(app: tauri::AppHandle, id: String) -> Res<PortsState> {
    blocking(move || ports_change(&app.state(), |c| ports::activate(c, &id))).await
}

#[tauri::command]
async fn ports_remove(app: tauri::AppHandle, id: String) -> Res<PortsState> {
    blocking(move || ports_change(&app.state(), |c| ports::remove(c, &id))).await
}

#[tauri::command]
async fn ports_rename(app: tauri::AppHandle, id: String, name: String) -> Res<PortsState> {
    blocking(move || ports_change(&app.state(), |c| ports::rename(c, &id, &name))).await
}

#[tauri::command]
async fn ports_detect(state: State<'_, AppState>) -> Res<Vec<ports::Found>> {
    let cfg = state.cfg.lock().unwrap().clone();
    blocking(move || Ok(ports::detect(&cfg))).await
}

#[tauri::command]
async fn ports_latest() -> Res<update::UpdateInfo> {
    blocking(|| update::latest_release("")).await
}

/// Installs a port into `parent` and adds it to the list. LarpCity becomes the active port.
#[tauri::command]
async fn ports_install(app: tauri::AppHandle, state: State<'_, AppState>, kind: String, parent: String) -> Res<PortsState> {
    let app2 = app.clone();
    let progress = move |done: u64, total: u64, stage: &str| {
        let _ = app2.emit("port-progress", (done, total, stage.to_string()));
    };
    if kind == "larpcity" {
        let root = blocking(move || update::install_fresh(std::path::Path::new(&parent), progress)).await?;
        // The package comes without game-dir.txt: Ocaso does configure.cmd's job. With a LarpCity
        // already set up, the new one uses the same game and the player's controls; otherwise the
        // app asks where the game is (larp_setup) and picks it then.
        let cfg = state.cfg.lock().unwrap().clone();
        let root2 = root.clone();
        let carried = blocking(move || Ok(setup::carry_over(&cfg, &root2))).await?;
        let r = root.to_string_lossy().into_owned();
        let mut id = String::new();
        let mut st = ports_change(&state, |c| {
            let p = ports::add(c, &r, None)?;
            id = p.id.clone();
            if util::is_larp_root(&root) {
                ports::activate(c, &p.id)?;
            }
            Ok(())
        })?;
        st.installed = id;
        st.carried = carried;
        return Ok(st);
    }
    let k2 = kind.clone();
    let progress2 = progress.clone();
    let (folder, tag) = blocking(move || ports::install_exe(&k2, std::path::Path::new(&parent), progress2)).await?;
    if kind == "vodka" {
        // Played from Ocaso: the same game as the active port, and the runtime files it needs,
        // downloaded now and checked one by one. Not picked yet: the player chooses it.
        let cfg = state.cfg.lock().unwrap().clone();
        let f2 = folder.clone();
        let mut carried = blocking(move || Ok(setup::carry_over(&cfg, &f2))).await?;
        let f3 = folder.clone();
        let parts = blocking(move || vodka::install(&f3, progress)).await;
        match parts {
            Ok(p) if !p.is_empty() => carried.push("se ha bajado lo que necesita (Direct3D 12, SDL3, DLSS, FSR y Streamline), comprobado".into()),
            Ok(_) => {}
            Err(e) => carried.push(format!("faltan sus componentes ({e}): pulsa «configurar» para bajarlos")),
        }
        let mut id = String::new();
        let mut st = ports_change(&state, |c| {
            id = ports::add_installed(c, &kind, &folder, tag)?.id;
            Ok(())
        })?;
        st.installed = id;
        st.carried = carried;
        return Ok(st);
    }
    ports_change(&state, |c| ports::add_installed(c, &kind, &folder, tag).map(|_| ()))
}

/// Downloads what VODKA needs that is missing (Direct3D 12, SDL3, DLSS, FSR, Streamline).
#[tauri::command]
async fn vodka_parts(app: tauri::AppHandle, state: State<'_, AppState>, id: String) -> Res<setup::Setup> {
    let cfg = state.cfg.lock().unwrap().clone();
    let p = cfg.ports.iter().find(|p| p.id == id && p.kind == "vodka").cloned().ok_or("ese VODKA ya no está en la lista")?;
    let app2 = app.clone();
    blocking(move || {
        vodka::install(std::path::Path::new(&p.root), move |done, total, stage| {
            let _ = app2.emit("port-progress", (done, total, stage.to_string()));
        })?;
        setup::state(&cfg, &id, false)
    })
    .await
}

/// What each port has published, read live from GitHub.
#[tauri::command]
async fn ports_catalog() -> Res<Vec<ports::Offer>> {
    blocking(|| Ok(ports::catalog())).await
}

/// Brings ReVIctory or Darner to its latest release (the old exe stays as a .bak).
#[tauri::command]
async fn ports_update(app: tauri::AppHandle, state: State<'_, AppState>, id: String) -> Res<String> {
    let port = state.cfg.lock().unwrap().ports.iter().find(|p| p.id == id).cloned().ok_or("ese port ya no está en la lista")?;
    let app2 = app.clone();
    let (tag, line) = blocking(move || {
        ports::update_exe(&port, move |done, total, stage| {
            let _ = app2.emit("port-progress", (done, total, stage.to_string()));
        })
    })
    .await?;
    if let Some(tag) = tag {
        let mut cfg = state.cfg.lock().unwrap();
        let mut next = cfg.clone();
        if let Some(q) = next.ports.iter_mut().find(|q| q.id == id) {
            q.version = tag;
            ports::sync_name(q, &q.version.clone());
        }
        util::save_config(&state.app_dir, &next)?;
        *cfg = next;
    }
    Ok(line)
}

/// Opens a port Ocaso does not manage with its own launcher.
#[tauri::command]
async fn ports_open(app: tauri::AppHandle, state: State<'_, AppState>, id: String) -> Res<String> {
    let cfg = state.cfg.lock().unwrap().clone();
    let name = cfg.ports.iter().find(|p| p.id == id).map(|p| p.name.clone()).unwrap_or_default();
    let line = blocking(move || ports::open_port(&cfg, &id)).await?;
    presence_while_running(&app, name, "Historia");
    Ok(line)
}

/// The game folder of ReVIctory (stored) or Darner (its own configure.cmd).
#[tauri::command]
fn ports_game_dir(state: State<AppState>, id: String, dir: Option<String>) -> Res<String> {
    let mut cfg = state.cfg.lock().unwrap();
    let mut next = cfg.clone();
    let line = ports::port_game_dir(&mut next, &id, dir)?;
    util::save_config(&state.app_dir, &next)?;
    *cfg = next;
    Ok(line)
}

// ---------- LarpCity's setup: game folder, NVIDIA shader heap (setup.rs) ----------

fn setup_id(state: &State<AppState>, id: Option<String>) -> String {
    id.filter(|s| !s.is_empty()).unwrap_or_else(|| state.cfg.lock().unwrap().active_port.clone())
}

/// Where a LarpCity's setup stands (the active one when `id` is empty). `search` walks the disks.
#[tauri::command]
async fn larp_setup(state: State<'_, AppState>, id: Option<String>, search: bool) -> Res<setup::Setup> {
    let id = setup_id(&state, id);
    let cfg = state.cfg.lock().unwrap().clone();
    blocking(move || setup::state(&cfg, &id, search)).await
}

/// Points a LarpCity at the game (configure.cmd's job). With `activate`, it becomes the one to play.
#[tauri::command]
async fn larp_setup_game(state: State<'_, AppState>, id: Option<String>, dir: String, activate: bool) -> Res<setup::Setup> {
    if util::larp_running().is_some() {
        return Err("cierra el juego antes de cambiar la carpeta del juego".into());
    }
    let id = setup_id(&state, id);
    let root = state.cfg.lock().unwrap().ports.iter().find(|p| p.id == id).map(|p| p.root.clone()).ok_or("ese port ya no está en la lista")?;
    blocking(move || setup::write_game_dir(std::path::Path::new(&root), &dir).map(|_| ())).await?;
    let active_ok = {
        let c = state.cfg.lock().unwrap();
        !c.active_port.is_empty() && util::is_game_root(std::path::Path::new(&c.larp_root))
    };
    if activate || !active_ok {
        let id2 = id.clone();
        ports_change(&state, |c| ports::activate(c, &id2))?;
    }
    let cfg = state.cfg.lock().unwrap().clone();
    blocking(move || setup::state(&cfg, &id, false)).await
}

/// Sets NVIDIA's shader heap for larp.exe; Windows asks the player for permission.
#[tauri::command]
async fn larp_setup_heap(state: State<'_, AppState>, id: Option<String>, mb: u32) -> Res<setup::Setup> {
    let id = setup_id(&state, id);
    let cfg = state.cfg.lock().unwrap().clone();
    let root = cfg.ports.iter().find(|p| p.id == id).map(|p| p.root.clone()).ok_or("ese port ya no está en la lista")?;
    blocking(move || {
        setup::set_heap(&std::path::Path::new(&root).join("bin").join("larp.exe"), mb)?;
        setup::state(&cfg, &id, false)
    })
    .await
}

#[tauri::command]
async fn game_find() -> Res<Vec<String>> {
    blocking(|| Ok(ports::find_game())).await
}

#[tauri::command]
async fn game_set_dir(state: State<'_, AppState>, dir: String) -> Res<String> {
    let p = paths(&state)?;
    blocking(move || ports::set_game_dir(&p, &dir)).await
}

// ---------- bringing saves: from a console, another port or a backup ----------

fn transfer_backups_dir(state: &State<AppState>) -> PathBuf {
    state.local_dir.join("copias-partidas")
}

#[derive(Serialize)]
struct TransferState {
    places: Vec<transfer::Place>,
    backups: Vec<TransferBackup>,
    xbox_downloads: Vec<String>,
}

#[derive(Serialize)]
struct TransferBackup {
    place: String,
    file: String,
    size: u64,
}

#[tauri::command]
async fn transfer_state(state: State<'_, AppState>) -> Res<TransferState> {
    let cfg = state.cfg.lock().unwrap().clone();
    let dir = transfer_backups_dir(&state);
    blocking(move || {
        Ok(TransferState {
            places: transfer::places(&cfg),
            backups: transfer::list_backups(&dir).into_iter().map(|(place, file, size)| TransferBackup { place, file, size }).collect(),
            xbox_downloads: transfer::xbox_downloads(),
        })
    })
    .await
}

/// The saves in a folder or zip, or in one of the places (`place:<id>`).
#[tauri::command]
async fn transfer_scan(state: State<'_, AppState>, source: String) -> Res<transfer::Scan> {
    let cfg = state.cfg.lock().unwrap().clone();
    blocking(move || {
        let path = match source.strip_prefix("place:") {
            Some(id) => std::path::Path::new(&transfer::place(&cfg, id)?.title_dir).join("saves"),
            None => PathBuf::from(source.trim().trim_matches('"')),
        };
        transfer::scan(&path)
    })
    .await
}

#[tauri::command]
async fn transfer_place_saves(state: State<'_, AppState>, place: String) -> Res<Vec<transfer::Candidate>> {
    let cfg = state.cfg.lock().unwrap().clone();
    blocking(move || Ok(transfer::place_saves(&transfer::place(&cfg, &place)?))).await
}

#[tauri::command]
async fn transfer_import(state: State<'_, AppState>, source: String, place: String, picks: Vec<transfer::Pick>) -> Res<String> {
    let cfg = state.cfg.lock().unwrap().clone();
    let dir = transfer_backups_dir(&state);
    blocking(move || {
        let path = match source.strip_prefix("place:") {
            Some(id) => std::path::Path::new(&transfer::place(&cfg, id)?.title_dir).join("saves"),
            None => PathBuf::from(source.trim().trim_matches('"')),
        };
        transfer::import(&path, &transfer::place(&cfg, &place)?, &picks, &dir, None)
    })
    .await
}

/// Everything from one port's folder to another's: story saves, profile and storage.
#[tauri::command]
async fn transfer_move_all(state: State<'_, AppState>, from: String, to: String) -> Res<String> {
    let cfg = state.cfg.lock().unwrap().clone();
    let dir = transfer_backups_dir(&state);
    blocking(move || {
        if from == to {
            return Err("el origen y el destino son el mismo".into());
        }
        transfer::move_all(&transfer::place(&cfg, &from)?, &transfer::place(&cfg, &to)?, &dir)
    })
    .await
}

#[tauri::command]
async fn transfer_restore(state: State<'_, AppState>, place: String, file: String) -> Res<String> {
    let cfg = state.cfg.lock().unwrap().clone();
    let dir = transfer_backups_dir(&state);
    blocking(move || {
        let p = transfer::places(&cfg).into_iter().find(|p| p.id.replace(':', "-") == place || p.id == place).ok_or("ese sitio de partidas ya no está")?;
        transfer::restore(&dir, &p, &file)
    })
    .await
}

/// PS5: converts a decrypted PS5 save with gta6-ps5-to-victory and answers with the zip it made,
/// which the page then scans like any other source.
#[tauri::command]
async fn transfer_ps5(app: tauri::AppHandle, state: State<'_, AppState>, path: String) -> Res<String> {
    let tools = state.local_dir.join("herramientas");
    let app2 = app.clone();
    // Ocaso converts it itself (ps5.rs): no other program runs.
    blocking(move || {
        ps5::convert_save(&tools, std::path::Path::new(path.trim().trim_matches('"')), transfer::unzip_to_temp, move |stage| {
            let _ = app2.emit("transfer-progress", (0u64, 0u64, stage.to_string()));
        })
        .map(|c| c.folder)
    })
    .await
}

// ---------- laptop mode and Discord ----------

#[tauri::command]
async fn power_status(state: State<'_, AppState>) -> Res<power::PowerStatus> {
    let cfg = state.cfg.lock().unwrap().clone();
    blocking(move || Ok(power::status(&cfg, true))).await
}

#[derive(Serialize)]
struct DiscordState {
    config: discord::DiscordConfig,
    status: String,
}

#[tauri::command]
fn discord_state(state: State<AppState>) -> DiscordState {
    DiscordState { config: state.cfg.lock().unwrap().discord.clone(), status: state.discord.state.lock().unwrap().clone() }
}

#[tauri::command]
fn discord_set(state: State<AppState>, config: discord::DiscordConfig) -> Res<DiscordState> {
    let mut c = config;
    c.app_id = c.app_id.trim().to_string();
    if !c.app_id.is_empty() && !c.app_id.chars().all(|x| x.is_ascii_digit()) {
        return Err("el ID de aplicación son solo números".into());
    }
    {
        let mut cfg = state.cfg.lock().unwrap();
        cfg.discord = c.clone();
        util::save_config(&state.app_dir, &cfg)?;
    }
    state.discord.configure(c.clone());
    Ok(DiscordState { config: c, status: String::new() })
}

/// Presence while a port Ocaso opened runs, cleared when no port is left running.
fn presence_while_running(app: &tauri::AppHandle, port: String, what: &str) {
    let st = app.state::<AppState>();
    let started = chrono::Local::now().timestamp();
    st.discord.set(Some(discord::activity(&port, what, started, None)));
    let app2 = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(20));
        while util::any_port_running().is_some() {
            std::thread::sleep(std::time::Duration::from_secs(15));
        }
        app2.state::<AppState>().discord.set(None);
    });
}

// ---------- other tools, inside Ocaso ----------

/// Opens a page in a window of Ocaso (no IPC: remote pages get no capabilities). Downloads made
/// there go to Downloads\Ocaso and are announced with "inapp-download".
fn open_inapp(app: &tauri::AppHandle, label: &str, title: &str, url: &str) -> Res<()> {
    if let Some(w) = app.get_webview_window(label) {
        let _ = w.unminimize();
        let _ = w.set_focus();
        return Ok(());
    }
    let dl = app.path().download_dir().unwrap_or_else(|_| std::env::temp_dir()).join("Ocaso");
    let app2 = app.clone();
    let parsed: tauri::Url = url.parse().map_err(|_| "dirección no válida".to_string())?;
    let w = tauri::WebviewWindowBuilder::new(app, label, tauri::WebviewUrl::External(parsed))
        .title(format!("{title} (en Ocaso)"))
        .inner_size(1200.0, 820.0)
        .on_download(move |_w, ev| {
            match ev {
                tauri::webview::DownloadEvent::Requested { url, destination } => {
                    let _ = std::fs::create_dir_all(&dl);
                    let name = destination
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .filter(|n| !n.is_empty())
                        .or_else(|| url.path_segments().and_then(|s| s.last().map(|x| x.to_string())).filter(|n| !n.is_empty()))
                        .unwrap_or_else(|| "descarga".into());
                    *destination = dl.join(name);
                }
                tauri::webview::DownloadEvent::Finished { path, success, .. } => {
                    if success {
                        if let Some(p) = path {
                            let _ = app2.emit("inapp-download", p.to_string_lossy().into_owned());
                        }
                    }
                }
                _ => {}
            }
            true
        })
        .build()
        .map_err(|e| format!("abrir la ventana: {e}"))?;
    let app3 = app.clone();
    let label3 = label.to_string();
    w.on_window_event(move |e| {
        if let tauri::WindowEvent::Destroyed = e {
            let _ = app3.emit("inapp-closed", label3.clone());
        }
    });
    Ok(())
}

/// Xbox: the cloud saves, downloaded by Ocaso (see xbox.rs).
#[tauri::command]
fn xbox_status(state: State<AppState>) -> xbox::XboxStatus {
    xbox::status(&state.local_dir)
}

/// Starts the Microsoft sign-in; "xbox-login" says how it ended ({ ok, gamertag | error }).
#[tauri::command]
async fn xbox_login(app: tauri::AppHandle, state: State<'_, AppState>) -> Res<xbox::DeviceCode> {
    let dir = state.local_dir.clone();
    blocking(move || {
        xbox::login_start(&dir, move |r| {
            let _ = app.emit("xbox-login", match r {
                Ok(g) => serde_json::json!({ "ok": true, "gamertag": g }),
                Err(e) => serde_json::json!({ "ok": false, "error": e }),
            });
            if let Some(w) = app.get_webview_window("microsoft") {
                let _ = w.close();
            }
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.set_focus();
            }
        })
    })
    .await
}

#[tauri::command]
fn xbox_logout(state: State<AppState>) -> Res<()> {
    xbox::logout(&state.local_dir)
}

/// Downloads the game's cloud saves and answers with the folder, for transfer_scan.
#[tauri::command]
async fn xbox_download(app: tauri::AppHandle, state: State<'_, AppState>) -> Res<String> {
    let dir = state.local_dir.clone();
    blocking(move || {
        let out = dir.join("nube-xbox").join(util::stamp());
        xbox::download(&dir, &out, |d, t, s| {
            let _ = app.emit("transfer-progress", (d, t, s.to_string()));
        })?;
        Ok(out.to_string_lossy().into_owned())
    })
    .await
}

#[derive(Serialize)]
struct CloudSlots {
    gamertag: String,
    slots: Vec<xbox::CloudSlot>,
    /// A lock of an earlier upload that couldn't be given back.
    lock_pending: bool,
    undo: Option<xbox::UndoInfo>,
    /// Uploading is only on the beta channel.
    beta: bool,
}

/// Beta: the story slots the signed-in account has in the cloud (only these can be replaced),
/// and the last upload that can be undone.
#[tauri::command]
async fn xbox_cloud_slots(state: State<'_, AppState>) -> Res<CloudSlots> {
    let dir = state.local_dir.clone();
    let beta = state.cfg.lock().unwrap().channel == "beta";
    blocking(move || {
        let l = xbox::cloud_slots(&dir)?;
        let undo = xbox::undo_info(&dir, &l.gamertag);
        Ok(CloudSlots { gamertag: l.gamertag, slots: l.slots, lock_pending: l.lock_pending, undo, beta })
    })
    .await
}

/// A save to upload: `source` is `place:<id>` (a place's saves) or a folder or zip; `id` is what
/// transfer_scan gave it.
fn save_in(cfg: &util::LauncherConfig, source: &str, id: &str) -> Res<transfer::Container> {
    let source = source.trim().trim_matches('"');
    let path = match source.strip_prefix("place:") {
        Some(p) => std::path::Path::new(&transfer::place(cfg, p)?.title_dir).join("saves"),
        None => match transfer::place(cfg, source) {
            Ok(p) if !source.contains(['\\', '/']) => std::path::Path::new(&p.title_dir).join("saves"),
            _ => PathBuf::from(source),
        },
    };
    transfer::container_in(&path, id)
}

/// Beta: what Ocaso reads from a save before it goes up, and why it can't, if it can't.
#[tauri::command]
async fn xbox_upload_check(state: State<'_, AppState>, source: String, id: String) -> Res<xbox::SaveCheck> {
    let cfg = state.cfg.lock().unwrap().clone();
    blocking(move || Ok(xbox::check_save(&save_in(&cfg, &source, &id)?.blobs))).await
}

fn xbox_beta(state: &State<'_, AppState>) -> Res<()> {
    if state.cfg.lock().unwrap().channel != "beta" {
        return Err("subir a la nube de Xbox está en pruebas: elige el canal beta en «ajustes»".into());
    }
    Ok(())
}

/// Beta: uploads one save to its own cloud slot ("xbox-progress" says how it goes). The slot as it
/// was is copied first into nube-xbox\antes-de-subir-<fecha>.
#[tauri::command]
async fn xbox_upload(app: tauri::AppHandle, state: State<'_, AppState>, source: String, id: String, slot: String) -> Res<String> {
    xbox_beta(&state)?;
    let cfg = state.cfg.lock().unwrap().clone();
    let dir = state.local_dir.clone();
    blocking(move || {
        let c = save_in(&cfg, &source, &id)?;
        let backup = dir.join("nube-xbox").join(format!("antes-de-subir-{}", util::stamp()));
        xbox::upload(&dir, &slot, &c.blobs, &backup, &|d, t, s| {
            let _ = app.emit("xbox-progress", (d, t, s.to_string()));
        })
    })
    .await
}

/// Beta: puts back what the last upload replaced, while the slot still has what it left.
#[tauri::command]
async fn xbox_undo(app: tauri::AppHandle, state: State<'_, AppState>) -> Res<String> {
    xbox_beta(&state)?;
    let dir = state.local_dir.clone();
    blocking(move || {
        let backup = dir.join("nube-xbox").join(format!("antes-de-deshacer-{}", util::stamp()));
        xbox::undo(&dir, &backup, &|d, t, s| {
            let _ = app.emit("xbox-progress", (d, t, s.to_string()));
        })
    })
    .await
}

/// Stops an upload that waits for the lock, or one that hasn't switched the slot yet.
#[tauri::command]
fn xbox_cancel() {
    xbox::cancel();
}

/// Gives back a lock an earlier upload couldn't.
#[tauri::command]
async fn xbox_release_lock(state: State<'_, AppState>) -> Res<String> {
    let dir = state.local_dir.clone();
    blocking(move || xbox::release_leftover_now(&dir)).await
}

/// Websites a step needs, only these, shown in a window of Ocaso.
#[tauri::command]
async fn inapp_site(app: tauri::AppHandle, site: String) -> Res<()> {
    let (title, url) = match site.as_str() {
        "garlicsaves" => ("garlicsaves.com", "https://garlicsaves.com/decrypt"),
        "microsoft" => ("Iniciar sesión en Microsoft", "https://www.microsoft.com/link"),
        _ => return Err("página desconocida".into()),
    };
    open_inapp(&app, &site, title, url)
}

/// The launcher's identifier before it became Ocaso: its folder is read once to bring settings over.
const LEGACY_IDENTIFIER: &str = "com.local.gta6enhanced";

/// Copies launcher.json and sessions.json from the pre-rename config folder the first time Ocaso
/// starts. Returns true when it did.
fn migrate_legacy_config(app_dir: &std::path::Path) -> bool {
    if app_dir.join("launcher.json").is_file() {
        return false;
    }
    let Some(old) = app_dir.parent().map(|p| p.join(LEGACY_IDENTIFIER)) else { return false };
    if !old.join("launcher.json").is_file() {
        return false;
    }
    let _ = std::fs::create_dir_all(app_dir);
    for f in ["launcher.json", "sessions.json"] {
        if old.join(f).is_file() {
            let _ = std::fs::copy(old.join(f), app_dir.join(f));
        }
    }
    true
}

/// The VODKA ports' names follow the version installed on disk; saved only when one changed.
fn sync_vodka_names(state: &State<AppState>) {
    let vodkas: Vec<(String, String, String)> = {
        let cfg = state.cfg.lock().unwrap();
        cfg.ports.iter().filter(|q| q.kind == "vodka").map(|q| (q.id.clone(), q.root.clone(), q.version.clone())).collect()
    };
    if vodkas.is_empty() {
        return;
    }
    let found: Vec<(String, String)> = vodkas.into_iter().map(|(id, root, known)| (id, vodka_update::installed_version(std::path::Path::new(&root)).unwrap_or(known))).collect();
    let mut cfg = state.cfg.lock().unwrap();
    let mut changed = false;
    for (id, now) in found {
        if let Some(q) = cfg.ports.iter_mut().find(|q| q.id == id && q.kind == "vodka") {
            changed |= ports::sync_name(q, &now);
        }
    }
    if changed {
        let _ = util::save_config(&state.app_dir, &cfg);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let app_dir = app.path().app_config_dir().unwrap_or_else(|_| PathBuf::from("."));
            let migrated = migrate_legacy_config(&app_dir);
            let mut cfg = util::load_config(&app_dir);
            if migrated {
                // They already set everything up with the old launcher: no first-run assistant.
                cfg.onboarded = true;
            }
            if console::is_console() {
                if !util::is_game_root(std::path::Path::new(&cfg.larp_root)) {
                    if let Some(m) = console::machine_config() {
                        cfg.larp_root = m.larp_root;
                    }
                }
                cfg.shortcut_offered = true;
                console::start_heartbeat();
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.set_decorations(false);
                    let _ = w.set_fullscreen(true);
                    let _ = w.set_focus();
                }
            }
            let _ = util::save_config(&app_dir, &cfg);
            // Ocaso closed during a safe-mode game: its mods go back where they were.
            for port in &cfg.ports {
                if let Ok(p) = Paths::new(&port.root) {
                    let _ = crash::restore(&p);
                }
            }
            let local_dir = app.path().app_local_data_dir().unwrap_or_else(|_| PathBuf::from("."));
            // Nothing to join from Discord any more: the online mods have their own server lists.
            let discord = discord::Discord::start(cfg.discord.clone(), |_| {});
            app.manage(AppState { app_dir, cfg: Mutex::new(cfg), session: Mutex::new(None), bench: Default::default(), local_dir, discord });
            // A VODKA updated since it was added still showed its old version in its name. Its
            // version is read out of vodka-launcher.exe (~18 MB): after start-up, not before it.
            let handle = app.handle().clone();
            std::thread::spawn(move || sync_vodka_names(&handle.state()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            overview, set_config, launch_plan, play, cache_status, sessions, get_settings, set_settings, get_options, set_options,
            get_controls, set_controls, list_slots, list_backups, backup_now, restore_backup, delete_backup, inspect_import, import_saves,
            init_sandbox, online_state, online_install, online_open, online_set_name, console_setup_status, console_setup, ghelper_status, bench_start, bench_status, bench_list, bench_delete, power, quit_console, cache_export, cache_inspect, cache_import, mods_state, mods_add, mods_remove, mods_toggle, shop, shop_install, shop_remove, shop_plan, shop_history, shop_image, ocaso_versions, ocaso_check, ocaso_set_channel, ocaso_install, hardware, heavy_processes, end_process,
            perf_report, diagnose, pipeline_count, zip_logs, nv_profile, create_shortcut, open_folder,
            update_check, update_install,
            ports_list, ports_add, ports_activate, ports_remove, ports_rename, ports_detect, ports_latest, ports_install, ports_catalog, ports_update, ports_open, ports_game_dir, transfer_state, transfer_scan, transfer_place_saves, transfer_import, transfer_move_all, transfer_restore, transfer_ps5, power_status, discord_state, discord_set, xbox_status, xbox_login, xbox_logout, xbox_download, xbox_cloud_slots, xbox_upload_check, xbox_upload, xbox_undo, xbox_cancel, xbox_release_lock, inapp_site,
            game_find, game_set_dir, larp_setup, larp_setup_game, larp_setup_heap, vodka_parts,
            vodka_settings::commands::vodka_graphics, vodka_settings::commands::vodka_check, vodka_settings::commands::vodka_set_launch, vodka_settings::commands::vodka_apply_profile, vodka_settings::commands::vodka_runtimes, vodka_settings::commands::vodka_runtime_action,
            shaders::vodka_shader_status, shaders::vodka_shader_prepare, shaders::vodka_shader_cancel, shaders::vodka_shader_repair, vodka_diag::vodka_diagnosis, vodka_diag::vodka_settings_compare, vodka_diag::vodka_settings_migrate,
            vodka_update::vodka_versions, vodka_update::vodka_install_version, vodka_update::vodka_undo, vodka_update::vodka_preflight,
            photos::photos_list, photos::photos_thumb, photos::photos_open_folder, photos::photos_open, photos::photos_copy, photos::photos_trash,
            saves::saves_cloud_state, saves::saves_cloud_set, saves::saves_cloud_copy_now, saves::saves_cloud_restore,
            tienda::shop_hotkeys, tienda::shop_set_mod_key,
            autotune::commands::autotune_status, autotune::commands::autotune_apply, autotune::commands::autotune_undo, autotune::commands::autotune_dismiss, autotune::commands::autotune_set_mode, autotune::commands::autotune_unmute, autotune::commands::playtime_days,
            power::commands::power_limits, power::commands::open_power_settings, power::commands::vodka_hdr_suggest
        ])
        .run(tauri::generate_context!())
        .expect("error al arrancar Ocaso");
}

#[cfg(test)]
mod real_install_tests {
    //! Read-only checks against the real Larp folder (set OCASO_ROOT). Nothing is written.
    use super::*;
    fn root() -> Option<Paths> {
        std::env::var("OCASO_ROOT").ok().and_then(|r| Paths::new(&r).ok())
    }
    #[test]
    fn reads_everything() {
        let Some(p) = root() else { return };
        let opts = ini::read_settings(&p, Profile::Main).unwrap();
        println!("settings: {} options", opts.len());
        for k in ["upscaler", "frame_generation", "frame_generator", "reflex", "texture_detail", "gamma", "rt_directional_shadows", "pipeline_cache_dir"] {
            let o = opts.iter().find(|o| o.key == k).unwrap();
            println!("  {k} = {} | {:?} | range {:?} | {} | {:?} | {}", o.value, o.values, o.range, o.section, o.env, o.title);
        }
        let r = perf::report(&p);
        println!("log: build {} | gpu {} | heap {:?} | caps {:?}", r.build, r.gpu, r.shader_heap_mib, r.capabilities.iter().map(|c| (&c.name, c.available, &c.detail)).collect::<Vec<_>>());
        println!("log: {} samples, avg {:.1} median {:.1} low {:.1} peak vram {:?}/{:?}, {} warn {} err, pacing {}", r.summary.samples, r.summary.avg_fps, r.summary.median_fps, r.summary.low_fps, r.summary.peak_vram, r.summary.vram_budget, r.warnings.len(), r.errors.len(), r.pacing.len());
        for s in saves::list_slots(&p, Profile::Main) {
            println!("slot {} {} {:?} {} {} {}", s.id, s.kind, s.name, s.version, s.size, s.modified);
        }
        println!("controls: {:?}", ini::read_controls(&p).unwrap().len());
        println!("options: {:?}", { let o = ini::read_options(&p); (o.frame_rate, o.stream_budget) });
        let req = launch::LaunchRequest { profile: Profile::Sandbox, series_s: true, intro: false, hdr: false, input: "mnk".into(), prompts: "keys".into() };
        let plan = launch::plan(&p, &req).unwrap();
        println!("plan: {} {:?}\n env {:?}", plan.larp_exe, plan.args, plan.env);
        let hw = system::hardware();
        println!("hw: {} {}c {}MB free {}MB commit {}/{} gpus {:?} rtx {:?} os {}", hw.cpu, hw.cores, hw.ram_mb, hw.ram_free_mb, hw.commit_used_mb, hw.commit_limit_mb, hw.gpus.iter().map(|g| (&g.name, g.vram_mb, &g.driver)).collect::<Vec<_>>(), hw.rtx_gen, hw.os);
        for c in system::diagnose(&p, false) {
            println!("diag [{}] {}: {}", c.status, c.title, c.detail);
        }
        let ms = mods::state(&p);
        println!("mods: {} in library, other {:?}", ms.library.len(), ms.other_locations.iter().map(|o| &o.path).collect::<Vec<_>>());
        println!("version: {:?}", system::version_of(&system::build_info(&p).0));
    }
}

#[cfg(test)]
mod setup_tasks {
    //! One-off setup run by hand against the real Larp folder (OCASO_ROOT), with the launcher's own code:
    //! cargo test --release -- --ignored --nocapture setup_tasks
    use super::*;
    use crate::util::Profile;

    #[test]
    #[ignore]
    fn install_mod_in_sandbox() {
        let p = Paths::new(&std::env::var("OCASO_ROOT").unwrap()).unwrap();
        let src = std::env::var("OCASO_MOD").unwrap();
        if !p.title_dir(Profile::Sandbox).join("settings.ini").is_file() {
            println!("sandbox: {}", saves::init_sandbox(&p, true).unwrap());
        }
        let info = mods::add(&p, vec![src], Some("Kerosene 0.10.0-alpha (compilado del código)".into())).unwrap();
        println!("added {} with {} files, loadable {:?}", info.id, info.files.len(), info.loadable);
        mods::set_enabled(&p, &info.id, Profile::Sandbox, true).unwrap();
        mods::set_enabled(&p, &info.id, Profile::Main, false).unwrap();

        // Round trip: place for sandbox, let the "mod" write a file, then switch to historia.
        let placed = mods::sync(&p, Profile::Sandbox).unwrap();
        let folder = p.root.join("mods");
        assert!(folder.join("ViceHook.dll").is_file() && folder.join("Kerosene.asi").is_file());
        std::fs::write(folder.join("Kerosene").join("bookmarks-prueba.ini"), "x=1\n").unwrap();
        println!("sandbox placed: {placed:?}");
        mods::sync(&p, Profile::Main).unwrap();
        assert!(!folder.join("ViceHook.dll").exists() && !folder.join("Kerosene").exists(), "historia must be clean");
        let lib = p.root.join("enhanced").join("mods").join(&info.id);
        assert!(lib.join("Kerosene").join("bookmarks-prueba.ini").is_file(), "the mod's own file went back to the library");
        std::fs::remove_file(lib.join("Kerosene").join("bookmarks-prueba.ini")).unwrap();
        let st = mods::state(&p);
        for e in &st.library { println!("library: {} main={} sandbox={}", e.info.name, e.main, e.sandbox); }
    }
}

#[cfg(test)]
mod import_real {
    use super::*;
    #[test]
    #[ignore]
    fn import_into_sandbox() {
        let p = Paths::new(&std::env::var("OCASO_ROOT").unwrap()).unwrap();
        let dir = std::env::var("OCASO_TEST_DIR").unwrap();
        let zip = std::env::var("OCASO_ZIP").unwrap_or(format!("{dir}\\prueba-saves.zip"));
        let pv = saves::inspect_import(&zip).unwrap();
        println!("prefix={} files={} partidas={:?} profile={}", pv.prefix, pv.files, pv.partidas, pv.has_profile);
        let before = saves::import_saves(&p, Profile::Sandbox, &zip, 10).unwrap();
        for s in saves::list_slots(&p, Profile::Sandbox) { println!("  sandbox: {} {} {} {}", s.id, s.version, s.kind, s.name); }
        println!("backup before: {before}");
        println!("sandbox slots now: {}", saves::list_slots(&p, Profile::Sandbox).len());
        println!("main slots: {}", saves::list_slots(&p, Profile::Main).len());
    }
}
