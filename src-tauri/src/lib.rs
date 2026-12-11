mod bench;
mod cache_share;
mod console;
mod coop;
mod crash;
mod discord;
mod gh;
mod ini;
mod launch;
mod mods;
mod perf;
mod power;
mod ports;
mod ps5;
mod vodka;
mod transfer;
mod saves;
mod setup;
mod selfup;
mod system;
mod tienda;
mod update;
mod util;
mod xbox;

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
    /// The connection test's stand-in host (coop-bot --serve-echo), while it runs.
    echo: Mutex<Option<std::process::Child>>,
    bench: bench::Shared,
    /// Where the co-op mod's files live (see coop_files_dir): outside the install folder, so an
    /// update of Ocaso never takes them away.
    coop_dir: PathBuf,
    /// %LOCALAPPDATA%\\es.ocaso.launcher: backups of saves, downloaded helper tools.
    local_dir: PathBuf,
    discord: discord::Discord,
}

fn stop_echo(state: &AppState) {
    if let Some(mut c) = state.echo.lock().unwrap().take() {
        let _ = c.kill();
        let _ = c.wait();
    }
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
    coop_ready: bool,
    lan_ip: String,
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
            coop_ready: false,
            lan_ip: coop::lan_ip().unwrap_or_default(),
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
                o.coop_ready = p.title_dir(Profile::Coop).is_dir();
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
fn set_config(state: State<AppState>, patch: ConfigPatch) -> Res<LauncherConfig> {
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
fn launch_plan(state: State<AppState>, profile: String) -> Res<launch::LaunchPlan> {
    let p = paths(&state)?;
    let cfg = state.cfg.lock().unwrap().clone();
    let req = launch::LaunchRequest { profile: Profile::parse(&profile)?, series_s: cfg.console == "s", intro: cfg.intro, hdr: cfg.hdr, input: cfg.input.clone(), prompts: cfg.prompts.clone() };
    launch::plan(&p, &req)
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
    if safe && prof == Profile::Coop {
        return Err("el modo seguro es para jugar solo: el co-op necesita su mod".into());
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
    if prof == Profile::Coop {
        if !p.title_dir(Profile::Coop).is_dir() {
            return Err("prepara primero el perfil co-op".into());
        }
        coop::check(&cfg.coop)?;
    }
    let res_dir = state.coop_dir.clone();
    stop_echo(&state); // the test host would hold the game's port
    if prof == Profile::Coop {
        // A trainer the store put beside the exe loads in every profile: no co-op while it is in.
        if let Some(name) = tienda::trainer_beside_exe(&p) {
            return Err(format!("{name} es un menú de trucos y se cargaría en el co-op: quítalo en «tienda» para jugar con tu amigo"));
        }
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
    let plan = launch::plan(&p, &req)?;
    let (backup, loaded) = {
        let p2 = Paths::new(&cfg.larp_root)?;
        let keep = cfg.keep_auto_backups;
        let do_backup = cfg.backup_before_launch;
        let co = cfg.coop.clone();
        blocking(move || {
            util::ensure_no_port_running("jugar")?;
            let mut b = if do_backup { saves::backup(&p2, prof, "antes-de-jugar", true, keep)?.map(|b| b.name) } else { None };
            if prof == Profile::Coop && co.role == "join" {
                // The host's story comes over before the game starts; a failure leaves our own saves.
                match coop::fetch_host_save(&p2, &res_dir, &co, keep) {
                    Ok(t) => b = Some(b.map(|x| format!("{x}; {t}")).unwrap_or(t)),
                    Err(e) => return Err(e),
                }
            }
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
            if prof == Profile::Coop {
                let placed = coop::place(&p2, &res_dir, &co)?;
                mods::record_placed(&p2, &placed)?;
                m.push("co-op online (larp-gta6-coop)".into());
            }
            Ok((b, m))
        })
        .await?
    };
    // VODKA, like its own launcher does before every game: NVIDIA's shader-heap profile for
    // vodka.exe (Windows asks once if it needs administrator rights).
    let mut power_note = power_note;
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
    // GPU temperature: a warning when it stays too high, the peak kept for the session record.
    let gpu_max = std::sync::Arc::new(Mutex::new(None::<f64>));
    {
        let (alive, gpu_max, app3) = (alive.clone(), gpu_max.clone(), app.clone());
        std::thread::spawn(move || {
            let m = power::watch(|| alive.load(std::sync::atomic::Ordering::Relaxed), |t| {
                let _ = app3.emit("gpu-hot", t);
            });
            *gpu_max.lock().unwrap() = m;
        });
    }
    // Discord: what is being played; when hosting co-op, the invite as a join secret.
    {
        let port_name = cfg.ports.iter().find(|p| p.id == cfg.active_port).map(|p| p.name.clone()).unwrap_or_else(|| "LarpCity".into());
        let what = match prof { Profile::Main => "Historia", Profile::Sandbox => "Sandbox", Profile::Coop => "Co-op" }.to_string();
        let hosting = prof == Profile::Coop && cfg.coop.role == "host";
        let (alive, app3, root) = (alive.clone(), app.clone(), cfg.larp_root.clone());
        let ts = start.started_ts;
        std::thread::spawn(move || {
            let mut last = None;
            while alive.load(std::sync::atomic::Ordering::Relaxed) {
                let coop = if hosting { Paths::new(&root).ok().and_then(|p| coop::status(&p)).filter(|s| s.running) } else { None };
                let a = discord::activity(&port_name, &what, ts, coop.as_ref().map(|s| (s.invite.as_str(), if s.peer_connected { 2 } else { 1 })));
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
            let gpu_temp_max = *gpu_max.lock().unwrap();
            let crashed = crash::explain(&crash::Ended { code, seconds, report: &rep, mods: &start.mods, safe: start.safe, closed_by_ocaso, vodka: p.vodka, gpu_temp_max });
            let before = read_sessions(&app2.state::<AppState>().app_dir).into_iter().last();
            let verdict = if start.safe { crash::verdict(crashed.is_none(), before.as_ref().and_then(|b| b.crash.as_ref())) } else { None };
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
            };
            let st = app2.state::<AppState>();
            append_session(&st.app_dir, &rec);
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

#[tauri::command]
fn console_setup_status(app: tauri::AppHandle) -> console::ConsoleSetup {
    console::setup_status(&console_resources(&app))
}

#[tauri::command]
fn console_setup(app: tauri::AppHandle, state: State<AppState>, action: String, performance: Option<String>) -> Res<()> {
    if console::is_console() {
        return Err("esto se hace desde tu cuenta normal de Windows".into());
    }
    let res = console_resources(&app);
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

#[tauri::command]
async fn init_coop(state: State<'_, AppState>, copy_saves: bool) -> Res<String> {
    let p = paths(&state)?;
    blocking(move || saves::init_profile(&p, Profile::Coop, copy_saves)).await
}

#[tauri::command]
fn set_coop(state: State<AppState>, coop: coop::CoopConfig) -> Res<LauncherConfig> {
    let mut c = coop;
    c.name = c.name.trim().to_string();
    c.host = c.host.trim().to_string();
    if c.role != "host" && c.role != "join" {
        return Err("el papel es anfitrión o unirse".into());
    }
    let mut cfg = state.cfg.lock().unwrap();
    cfg.coop = c;
    util::save_config(&state.app_dir, &cfg)?;
    Ok(cfg.clone())
}

#[tauri::command]
fn coop_new_code(state: State<AppState>) -> Res<LauncherConfig> {
    let mut cfg = state.cfg.lock().unwrap();
    cfg.coop.token = coop::new_token();
    util::save_config(&state.app_dir, &cfg)?;
    Ok(cfg.clone())
}

#[tauri::command]
fn coop_join_invite(state: State<AppState>, invite: String) -> Res<LauncherConfig> {
    let (host, token) = coop::parse_invite(&invite)?;
    let mut cfg = state.cfg.lock().unwrap();
    cfg.coop.role = "join".into();
    cfg.coop.host = host;
    cfg.coop.token = token;
    util::save_config(&state.app_dir, &cfg)?;
    Ok(cfg.clone())
}

#[tauri::command]
fn coop_echo(state: State<AppState>, on: bool) -> Res<bool> {
    stop_echo(&state);
    if on {
        let res = state.coop_dir.clone();
        let c = state.cfg.lock().unwrap().coop.clone();
        let child = coop::start_echo(&res, &c)?;
        *state.echo.lock().unwrap() = Some(child);
    }
    Ok(on)
}

#[tauri::command]
fn coop_echo_running(state: State<AppState>) -> bool {
    let mut g = state.echo.lock().unwrap();
    match g.as_mut().map(|c| c.try_wait()) {
        Some(Ok(None)) => true,
        _ => { *g = None; false }
    }
}

#[tauri::command]
async fn coop_ping(state: State<'_, AppState>) -> Res<coop::PingResult> {
    let res = state.coop_dir.clone();
    let c = state.cfg.lock().unwrap().coop.clone();
    blocking(move || coop::ping(&res, &c)).await
}

#[tauri::command]
async fn coop_status(state: State<'_, AppState>) -> Res<Option<coop::CoopStatus>> {
    let p = paths(&state)?;
    blocking(move || Ok(coop::status(&p))).await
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
fn end_process(pid: u32) -> Res<()> {
    if util::larp_running() == Some(pid) {
        CLOSED_BY_OCASO.store(pid, std::sync::atomic::Ordering::SeqCst);
    }
    system::end_process(pid)
}

#[tauri::command]
async fn perf_report(state: State<'_, AppState>) -> Res<perf::LogReport> {
    let p = paths(&state)?;
    blocking(move || Ok(perf::report(&p))).await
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
fn create_shortcut(state: State<AppState>) -> Res<String> {
    let r = system::create_shortcut()?;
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
        "saves-coop" => p.saves_dir(Profile::Coop),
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

#[tauri::command]
fn ports_add(state: State<AppState>, folder: String, name: Option<String>) -> Res<PortsState> {
    ports_change(&state, |c| ports::add(c, &folder, name).map(|_| ()))
}

#[tauri::command]
fn ports_activate(state: State<AppState>, id: String) -> Res<PortsState> {
    ports_change(&state, |c| ports::activate(c, &id))
}

#[tauri::command]
fn ports_remove(state: State<AppState>, id: String) -> Res<PortsState> {
    ports_change(&state, |c| ports::remove(c, &id))
}

#[tauri::command]
fn ports_rename(state: State<AppState>, id: String, name: String) -> Res<PortsState> {
    ports_change(&state, |c| ports::rename(c, &id, &name))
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
}

/// Beta: the slots the signed-in account has in the cloud (only these can be replaced).
#[tauri::command]
async fn xbox_cloud_slots(state: State<'_, AppState>) -> Res<CloudSlots> {
    let dir = state.local_dir.clone();
    blocking(move || xbox::cloud_slots(&dir).map(|(gamertag, slots)| CloudSlots { gamertag, slots })).await
}

/// Beta: uploads one save of a port to a cloud slot, after downloading every cloud save as a copy.
#[tauri::command]
async fn xbox_upload(app: tauri::AppHandle, state: State<'_, AppState>, place: String, id: String, slot: String) -> Res<String> {
    if state.cfg.lock().unwrap().channel != "beta" {
        return Err("subir a la nube de Xbox está en pruebas: elige el canal beta en «ajustes»".into());
    }
    let cfg = state.cfg.lock().unwrap().clone();
    let dir = state.local_dir.clone();
    blocking(move || {
        let p = transfer::place(&cfg, &id_place(&place))?;
        let c = transfer::container_of(&p, &id)?;
        let backup = dir.join("nube-xbox").join(format!("antes-de-subir-{}", util::stamp()));
        let line = xbox::upload(&dir, &slot, &c.blobs, &backup, |d, t, s| {
            let _ = app.emit("transfer-progress", (d, t, s.to_string()));
        })?;
        Ok(format!("{line} La copia de cómo estaba tu nube está en {}.", backup.display()))
    })
    .await
}

fn id_place(p: &str) -> String {
    p.strip_prefix("place:").unwrap_or(p).to_string()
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

// ---------- co-op mod files ----------

#[derive(Serialize)]
struct CoopModState {
    installed: bool,
    bot: bool,
    folder: String,
}

#[tauri::command]
fn coop_mod_state(state: State<AppState>) -> CoopModState {
    CoopModState {
        installed: state.coop_dir.join(coop::DLL).is_file(),
        bot: state.coop_dir.join("coop-bot.exe").is_file(),
        folder: state.coop_dir.to_string_lossy().into_owned(),
    }
}

/// Copies coop_mod.dll and coop-bot.exe, picked by the player, into the co-op mod folder.
#[tauri::command]
fn coop_mod_import(state: State<AppState>, files: Vec<String>) -> Res<CoopModState> {
    let mut copied = 0;
    for f in &files {
        let src = PathBuf::from(f);
        let name = src.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        let target = match name.as_str() {
            "coop_mod.dll" => coop::DLL,
            "coop-bot.exe" => "coop-bot.exe",
            _ => continue,
        };
        let head = std::fs::read(&src).map_err(util::err("leer el archivo"))?;
        if !head.starts_with(b"MZ") {
            return Err(format!("{} no es un programa de Windows", src.display()));
        }
        std::fs::create_dir_all(&state.coop_dir).map_err(util::err("crear la carpeta del mod co-op"))?;
        std::fs::write(state.coop_dir.join(target), head).map_err(util::err("guardar el mod co-op"))?;
        copied += 1;
    }
    if copied == 0 {
        return Err("elige coop_mod.dll y coop-bot.exe".into());
    }
    Ok(coop_mod_state(state))
}

#[tauri::command]
async fn init_coop_from(state: State<'_, AppState>, from: String) -> Res<String> {
    let p = paths(&state)?;
    let from = match from.as_str() {
        "none" => None,
        f => Some(Profile::parse(f)?),
    };
    blocking(move || saves::init_profile_from(&p, Profile::Coop, from)).await
}

/// Where the co-op mod's files are kept: %LOCALAPPDATA%\es.ocaso.launcher\extras\coop. The
/// first time, files from an install made before the rename (or bundled with a local build) are
/// copied there.
fn coop_files_dir(app: &tauri::App) -> PathBuf {
    let dir = app.path().app_local_data_dir().unwrap_or_else(|_| PathBuf::from(".")).join("extras").join("coop");
    if dir.join(coop::DLL).is_file() {
        return dir;
    }
    let mut sources = vec![];
    if let Ok(r) = app.path().resource_dir() {
        sources.push(r.join("coop"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        sources.push(local.join(LEGACY_NAME).join("coop"));
    }
    if let Some(src) = sources.into_iter().find(|s| s.join(coop::DLL).is_file()) {
        let _ = std::fs::create_dir_all(&dir);
        for f in [coop::DLL, "coop-bot.exe", "ORIGEN.txt"] {
            if src.join(f).is_file() {
                let _ = std::fs::copy(src.join(f), dir.join(f));
            }
        }
    }
    dir
}

/// The launcher's name before it became Ocaso: its folders are read once to bring settings over.
const LEGACY_NAME: &str = "GTA VI Enhanced";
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
            let coop_dir = coop_files_dir(app);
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
            let handle = app.handle().clone();
            let discord = discord::Discord::start(cfg.discord.clone(), move |secret| {
                // A friend's invite, from pressing Join on our Discord presence: fill it in like a pasted one.
                let Ok((host, token)) = coop::parse_invite(&secret) else { return };
                let st = handle.state::<AppState>();
                let mut cfg = st.cfg.lock().unwrap();
                cfg.coop.role = "join".into();
                cfg.coop.host = host.clone();
                cfg.coop.token = token;
                let _ = util::save_config(&st.app_dir, &cfg);
                let _ = handle.emit("discord-join", host);
                if let Some(w) = handle.get_webview_window("main") {
                    let _ = w.unminimize();
                    let _ = w.set_focus();
                }
            });
            app.manage(AppState { app_dir, cfg: Mutex::new(cfg), session: Mutex::new(None), echo: Mutex::new(None), bench: Default::default(), coop_dir, local_dir, discord });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            overview, set_config, launch_plan, play, cache_status, sessions, get_settings, set_settings, get_options, set_options,
            get_controls, set_controls, list_slots, list_backups, backup_now, restore_backup, delete_backup, inspect_import, import_saves,
            init_sandbox, init_coop, set_coop, coop_new_code, coop_join_invite, coop_status, coop_echo, coop_echo_running, coop_ping, console_setup_status, console_setup, ghelper_status, bench_start, bench_status, bench_list, bench_delete, power, quit_console, cache_export, cache_inspect, cache_import, mods_state, mods_add, mods_remove, mods_toggle, shop, shop_install, shop_remove, shop_plan, shop_history, shop_image, ocaso_versions, ocaso_check, ocaso_set_channel, ocaso_install, hardware, heavy_processes, end_process,
            perf_report, diagnose, pipeline_count, zip_logs, nv_profile, create_shortcut, open_folder,
            update_check, update_install,
            ports_list, ports_add, ports_activate, ports_remove, ports_rename, ports_detect, ports_latest, ports_install, ports_catalog, ports_update, ports_open, ports_game_dir, transfer_state, transfer_scan, transfer_place_saves, transfer_import, transfer_move_all, transfer_restore, transfer_ps5, power_status, discord_state, discord_set, xbox_status, xbox_login, xbox_logout, xbox_download, xbox_cloud_slots, xbox_upload, inapp_site,
            game_find, game_set_dir, larp_setup, larp_setup_game, larp_setup_heap, vodka_parts,coop_mod_state, coop_mod_import, init_coop_from
        ])
        .build(tauri::generate_context!())
        .expect("error al arrancar Ocaso")
        .run(|app, ev| {
            if let tauri::RunEvent::Exit = ev {
                stop_echo(&app.state::<AppState>());
            }
        });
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
