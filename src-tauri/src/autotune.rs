//! The adjustment after each game: what the last games say about the machine (memory short, the
//! CPU or the card holding the frame rate back, room to spare) and the one step of VODKA's
//! settings that answers it. By default Ocaso proposes and the player applies; in «automático»
//! it applies one step after a game. Every step can be undone, and a value the player changed by
//! hand after Ocaso set it is never touched again (like crash.rs does with safe mode).
//!
//! Also the time played: per day, port and version (playtime.json beside sessions.json).
//!
//! Only VODKA's own values are written (vodka_settings::DEFS), through ini::write_settings, which
//! keeps a copy of settings.ini first (util::backup_file).

use crate::perf::{LogReport, VramObserved};
use crate::runtimes::Card;
use crate::util::{Paths, Profile, Res};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// A game shorter than this says nothing about the machine.
pub const MIN_MINUTES: f64 = 10.0;

/// What Ocaso adds to each session record (sessions.json), for the rules and the history.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SessionExtra {
    pub port: String,
    pub port_version: String,
    /// Frame times of VODKA's pacing lines (ms).
    pub median_ms: Option<f64>,
    pub p99_ms: Option<f64>,
    pub hitches_50: u32,
    pub hitches_100: u32,
    pub median_fps: f64,
    pub gpu_busy: Option<f64>,
    pub vram_budget: Option<u32>,
    /// From vram-observed.json: share of samples over VODKA's target (%), highest pressure level.
    pub vram_over_target: Option<f64>,
    pub vram_pressure: Option<u64>,
    pub vram_peak_observed: Option<u64>,
    /// The frame limit in force (settings.ini, else options.ini).
    pub fps_cap: Option<u32>,
    /// A short digest of the VODKA settings it was played with.
    pub settings_hash: String,
    /// Kinds of the advisor's alerts (Vram, Memory, SharedMemory, Shaders).
    pub alerts: Vec<String>,
    /// What the rules made of it ("vram", "shaders", "cpu", "gpu", "margen", "bien", "descartada").
    pub diagnosis: String,
    /// Why, in Spanish (English in src/i18n/en/vodka-graphics.ts).
    pub reason: String,
}

// ---------------------------------------------------------------------------------------------
// The figures and the diagnosis
// ---------------------------------------------------------------------------------------------

/// Everything a diagnosis looks at, from one game.
#[derive(Clone, Debug, Default)]
pub struct Figures {
    pub minutes: f64,
    pub crashed: bool,
    pub safe: bool,
    /// The first game after the port changed version: shaders were being translated again.
    pub first_after_update: bool,
    pub samples: usize,
    pub avg_fps: f64,
    pub low_fps: f64,
    pub gpu_busy: Option<f64>,
    pub peak_vram: Option<u32>,
    pub vram_budget: Option<u32>,
    pub vram_over_target: Option<f64>,
    pub vram_pressure: Option<u64>,
    pub alerts: Vec<String>,
    pub fps_cap: Option<u32>,
    pub median_ms: Option<f64>,
    pub p99_ms: Option<f64>,
}

impl Figures {
    /// Peak use of the card's memory against its budget (0..1+).
    pub fn vram_share(&self) -> Option<f64> {
        match (self.peak_vram, self.vram_budget) {
            (Some(p), Some(b)) if b > 0 => Some(p as f64 / b as f64),
            _ => None,
        }
    }
    fn cap(&self) -> f64 {
        self.fps_cap.map(f64::from).filter(|c| *c > 0.0).unwrap_or(60.0)
    }
    fn alert(&self, kind: &str) -> bool {
        self.alerts.iter().any(|a| a == kind)
    }
}

/// What one game says: (diagnosis, reason). The order matters: memory first (a full card makes
/// everything else look wrong), then shaders still compiling, then where the frame rate goes.
pub fn diagnose(f: &Figures) -> (&'static str, String) {
    if f.minutes < MIN_MINUTES {
        return ("descartada", format!("partida de {:.0} min: hacen falta {MIN_MINUTES:.0} para sacar conclusiones", f.minutes));
    }
    if f.crashed {
        return ("descartada", "la partida se cerró por un fallo".into());
    }
    if f.safe {
        return ("descartada", "partida en modo seguro".into());
    }
    if f.first_after_update {
        return ("descartada", "primera partida tras actualizar: los shaders se estaban traduciendo".into());
    }
    if f.samples == 0 {
        return ("descartada", "el registro no trae cifras de fps".into());
    }
    let share = f.vram_share();
    let vram_short = share.is_some_and(|s| s > 0.95) || f.vram_pressure.is_some_and(|p| p >= 1) || f.vram_over_target.is_some_and(|p| p > 2.0) || f.alert("Vram");
    if vram_short {
        let pct = share.map(|s| format!("VRAM al {:.0} %", s * 100.0)).unwrap_or_else(|| "VRAM llena".into());
        return ("vram", format!("{pct}: falta memoria de vídeo"));
    }
    if f.alert("Shaders") {
        return ("shaders", "VODKA avisó de shaders aún compilándose".into());
    }
    let cap = f.cap();
    let low = f.avg_fps < cap * 0.9;
    if low {
        match f.gpu_busy {
            Some(b) if b < 85.0 => return ("cpu", format!("{:.0} fps de {cap:.0} con la gráfica al {b:.0} %: limita el procesador", f.avg_fps)),
            Some(b) if b > 95.0 => return ("gpu", format!("{:.0} fps de {cap:.0} con la gráfica al {b:.0} %: limita la gráfica", f.avg_fps)),
            _ => {}
        }
    }
    let steady = f.low_fps >= cap * 0.95;
    let smooth = matches!((f.p99_ms, f.median_ms), (Some(p), Some(m)) if m > 0.0 && p < 1.5 * m);
    if steady && smooth && share.is_some_and(|s| s < 0.8) {
        return ("margen", format!("{:.0} fps clavados y VRAM al {:.0} %: sobra margen", f.avg_fps, share.unwrap_or(0.0) * 100.0));
    }
    ("bien", "nada que cambiar".into())
}

// ---------------------------------------------------------------------------------------------
// The steps
// ---------------------------------------------------------------------------------------------

/// One value a proposal changes.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Change {
    pub key: String,
    pub from: String,
    pub to: String,
}

const TEXTURES: &[&str] = &["full", "1 level down", "2 levels down"];
/// Heaviest first (vodka_settings DEFS, upscaler_mode).
const MODES: &[&str] = &["native", "ultra quality", "quality", "balanced", "performance", "ultra performance"];
const DRAW: &[&str] = &["50%", "60%", "70%", "80%", "90%", "100%", "125%", "150%"];
const DENSITY: &[&str] = &["40%", "50%", "65%", "75%", "85%", "100%", "125%", "150%"];

/// The value in force: "default" (or missing) is the option's own default.
fn effective(cur: &HashMap<String, String>, key: &str) -> String {
    let v = cur.get(key).map(String::as_str).unwrap_or("default");
    if v != "default" && v != "auto" {
        return v.to_string();
    }
    match key {
        // settings.rs:598-614: "auto" and "default" are performance.
        "upscaler_mode" => "performance".into(),
        _ => crate::vodka_settings::def(key).map(|d| d.default.to_string()).filter(|d| !d.is_empty()).unwrap_or_else(|| v.to_string()),
    }
}

fn step(list: &[&'static str], v: &str, by: isize) -> Option<&'static str> {
    let i = list.iter().position(|x| *x == v)? as isize + by;
    (0..list.len() as isize).contains(&i).then(|| list[i as usize])
}

fn change(cur: &HashMap<String, String>, key: &str, to: &str) -> Change {
    Change { key: key.into(), from: cur.get(key).cloned().unwrap_or_else(|| "default".into()), to: to.into() }
}

/// The one step that answers `diagnosis` from the settings `cur` (settings.ini), on `card`, never
/// beyond the quality profile (`ceiling`, hw_profiles "calidad") when going up, and never on a key
/// the player pinned. None: nothing to change (or "shaders": prepare them instead).
pub fn next_step(diagnosis: &str, cur: &HashMap<String, String>, card: &Card, ceiling: &HashMap<String, String>, pinned: &[String]) -> Option<Vec<Change>> {
    let free = |k: &str| !pinned.iter().any(|p| p == k);
    let on = |k: &str| effective(cur, k) == "on";
    let vram_gb = card.vram_mb as f64 / 1024.0;
    match diagnosis {
        "vram" => {
            // Textures, Ray Reconstruction (under 10 GB), Neural Rendering, Frame Warp, upscaling.
            let tex = effective(cur, "texture_detail");
            if free("texture_detail") {
                if let Some(to) = step(TEXTURES, &tex, 1) {
                    return Some(vec![change(cur, "texture_detail", to)]);
                }
            }
            if free("ray_reconstruction") && on("ray_reconstruction") && card.vram_mb > 0 && vram_gb < 10.0 {
                return Some(vec![change(cur, "ray_reconstruction", "off")]);
            }
            for k in ["neural_rendering", "frame_warp"] {
                if free(k) && on(k) {
                    return Some(vec![change(cur, k, "off")]);
                }
            }
            if free("upscaler_mode") {
                if let Some(to) = step(MODES, &effective(cur, "upscaler_mode"), 1) {
                    return Some(vec![change(cur, "upscaler_mode", to)]);
                }
            }
            None
        }
        "cpu" => {
            // Draw distance first, then crowds and traffic together.
            if free("draw_scale") {
                if let Some(to) = step(DRAW, &effective(cur, "draw_scale"), -1) {
                    return Some(vec![change(cur, "draw_scale", to)]);
                }
            }
            if free("crowd_density") && free("traffic_density") {
                let c = step(DENSITY, &effective(cur, "crowd_density"), -1);
                let t = step(DENSITY, &effective(cur, "traffic_density"), -1);
                let v: Vec<Change> = [("crowd_density", c), ("traffic_density", t)].into_iter().filter_map(|(k, to)| to.map(|to| change(cur, k, to))).collect();
                if !v.is_empty() {
                    return Some(v);
                }
            }
            None
        }
        "gpu" => {
            if free("upscaler_mode") && effective(cur, "upscaler") != "off" {
                if let Some(to) = step(MODES, &effective(cur, "upscaler_mode"), 1) {
                    return Some(vec![change(cur, "upscaler_mode", to)]);
                }
            }
            // Frame generation 2x where DLSS generates frames (RTX 40 or newer).
            let fg_off = matches!(effective(cur, "frame_generation").as_str(), "off" | "default");
            if free("frame_generation") && fg_off && card.nvidia() && card.rtx_gen.unwrap_or(0) >= 40 && effective(cur, "upscaler") != "off" {
                return Some(vec![change(cur, "frame_generation", "2x"), change(cur, "frame_generator", "dlss")]);
            }
            None
        }
        "margen" => {
            // One step up, never past the quality profile.
            let up = |list: &[&str], key: &str| -> Option<Change> {
                if !free(key) {
                    return None;
                }
                let now = effective(cur, key);
                let top = effective(ceiling, key);
                let (i, j) = (list.iter().position(|x| *x == now)?, list.iter().position(|x| *x == top)?);
                (j < i).then(|| change(cur, key, list[i - 1]))
            };
            let down_is_up = |list: &[&str], key: &str| -> Option<Change> {
                if !free(key) {
                    return None;
                }
                let now = effective(cur, key);
                let top = effective(ceiling, key);
                let (i, j) = (list.iter().position(|x| *x == now)?, list.iter().position(|x| *x == top)?);
                (j > i).then(|| change(cur, key, list[i + 1]))
            };
            up(TEXTURES, "texture_detail")
                .or_else(|| up(MODES, "upscaler_mode"))
                .or_else(|| down_is_up(DRAW, "draw_scale"))
                .map(|c| vec![c])
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------
// The state: proposals, history, mode
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Proposal {
    pub id: String,
    pub created: String,
    /// The port's folder and the profile it is for.
    pub root: String,
    pub profile: String,
    pub diagnosis: String,
    pub reason: String,
    /// The figures, for the card: «52 fps de media, mínimos de 38, 14 tirones, VRAM al 97 %».
    pub avg_fps: f64,
    pub low_fps: f64,
    pub hitches: u32,
    pub vram_pct: Option<f64>,
    pub changes: Vec<Change>,
    /// "preparar_shaders" when the answer is not a setting.
    pub action: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Applied {
    pub id: String,
    pub when: String,
    pub root: String,
    pub profile: String,
    pub diagnosis: String,
    pub changes: Vec<Change>,
    /// Applied by itself («automático»).
    pub auto: bool,
    pub undone: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct State {
    /// "proponer" (default), "automatico" or "apagado".
    pub mode: String,
    pub pending: Option<Proposal>,
    pub history: Vec<Applied>,
    /// Diagnoses the player asked not to be proposed again.
    pub muted: Vec<String>,
    /// The last counted game: (diagnosis, settings hash).
    pub last: Option<(String, String)>,
}

impl Default for State {
    fn default() -> Self {
        State { mode: "proponer".into(), pending: None, history: vec![], muted: vec![], last: None }
    }
}

fn state_path(app_dir: &Path) -> PathBuf {
    app_dir.join("autotune.json")
}

pub fn load(app_dir: &Path) -> State {
    std::fs::read_to_string(state_path(app_dir)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save(app_dir: &Path, s: &State) -> Res<()> {
    std::fs::create_dir_all(app_dir).map_err(crate::util::err("crear la carpeta de Ocaso"))?;
    crate::util::write_atomic(&state_path(app_dir), serde_json::to_string_pretty(s).unwrap().as_bytes())
}

/// Keys the player changed by hand after Ocaso set them: their current value is not the one
/// Ocaso wrote last. Ocaso leaves them alone from then on.
pub fn pinned(history: &[Applied], root: &str, profile: &str, cur: &HashMap<String, String>) -> Vec<String> {
    let mut last: HashMap<&str, &str> = HashMap::new();
    for a in history.iter().filter(|a| a.root == root && a.profile == profile && !a.undone) {
        for c in &a.changes {
            last.insert(c.key.as_str(), c.to.as_str());
        }
    }
    let mut v: Vec<String> = last.into_iter().filter(|(k, to)| cur.get(*k).map(String::as_str).unwrap_or("default") != *to).map(|(k, _)| k.to_string()).collect();
    v.sort();
    v
}

/// A short digest of the VODKA settings in `cur` (only the keys of VODKA's table, sorted).
pub fn settings_hash(cur: &HashMap<String, String>) -> String {
    let mut keys: Vec<&String> = cur.keys().filter(|k| crate::vodka_settings::def(k).is_some()).collect();
    keys.sort();
    let mut h = Sha256::new();
    for k in keys {
        h.update(k.as_bytes());
        h.update(b"=");
        h.update(cur[k].as_bytes());
        h.update(b"\n");
    }
    h.finalize().iter().take(6).map(|b| format!("{b:02x}")).collect()
}

/// What to do after a counted game with `diagnosis`: a proposal only when the game before said
/// the same with the same settings (two in a row), it is not muted and there is a step.
pub fn decide(st: &State, diagnosis: &str, hash: &str) -> bool {
    let actionable = matches!(diagnosis, "vram" | "shaders" | "cpu" | "gpu" | "margen");
    let twice = st.last.as_ref().is_some_and(|(d, h)| d == diagnosis && h == hash);
    actionable && twice && !st.muted.iter().any(|m| m == diagnosis) && st.mode != "apagado"
}

fn stamp() -> String {
    chrono::Local::now().format("%Y%m%d-%H%M%S").to_string()
}

fn ini_map(paths: &Paths, profile: Profile) -> HashMap<String, String> {
    crate::ini::read_settings(paths, profile).map(|o| o.into_iter().map(|o| (o.key, o.value)).collect()).unwrap_or_default()
}

/// The frame limit in force: settings.ini's frame_rate, else options.ini's (what Ocaso passes).
pub fn fps_cap(paths: &Paths, cur: &HashMap<String, String>) -> Option<u32> {
    cur.get("frame_rate").and_then(|v| v.parse().ok()).or_else(|| crate::ini::read_options(paths).frame_rate.parse().ok())
}

/// The figures and Ocaso's additions for one ended game (lib.rs, before the record is saved).
/// `prev`: the record before it, to tell the first game after an update.
#[allow(clippy::too_many_arguments)]
pub fn session_extra(paths: &Paths, profile: Profile, rep: &LogReport, port: (&str, &str), minutes: f64, crashed: bool, safe: bool, prev: Option<&SessionExtra>) -> (SessionExtra, Figures) {
    let cur = ini_map(paths, profile);
    let observed: Option<VramObserved> = if paths.vodka { crate::perf::read_vram_observed(paths, profile) } else { None };
    let (median_ms, p99_ms) = crate::perf::pacing_figures(&rep.pacing);
    let alerts: Vec<String> = {
        let mut v: Vec<String> = rep.alerts.iter().map(|a| a.kind.clone()).collect();
        v.sort();
        v.dedup();
        v
    };
    let mut x = SessionExtra {
        port: port.0.to_string(),
        port_version: port.1.to_string(),
        median_ms: median_ms.map(|v| (v * 10.0).round() / 10.0),
        p99_ms: p99_ms.map(|v| (v * 10.0).round() / 10.0),
        hitches_50: rep.hitches_50,
        hitches_100: rep.hitches_100,
        median_fps: (rep.summary.median_fps * 10.0).round() / 10.0,
        gpu_busy: rep.summary.avg_gpu_busy.map(|b| b.round()),
        vram_budget: rep.summary.vram_budget,
        vram_over_target: observed.as_ref().map(|o| (o.over_target_pct() * 10.0).round() / 10.0),
        vram_pressure: observed.as_ref().map(|o| o.max_pressure_level),
        vram_peak_observed: observed.as_ref().map(|o| o.peak_used_mb),
        fps_cap: fps_cap(paths, &cur),
        settings_hash: settings_hash(&cur),
        alerts: alerts.clone(),
        ..Default::default()
    };
    let first_after_update = prev.is_some_and(|p| !p.port_version.is_empty() && p.port == x.port && p.port_version != x.port_version);
    let f = Figures {
        minutes,
        crashed,
        safe,
        first_after_update,
        samples: rep.summary.samples,
        avg_fps: rep.summary.avg_fps,
        low_fps: rep.summary.low_fps,
        gpu_busy: rep.summary.avg_gpu_busy,
        peak_vram: rep.summary.peak_vram.or(observed.as_ref().map(|o| o.peak_used_mb as u32)),
        vram_budget: rep.summary.vram_budget.or(observed.as_ref().map(|o| o.median_budget_mb as u32)),
        vram_over_target: x.vram_over_target,
        vram_pressure: x.vram_pressure,
        alerts,
        fps_cap: x.fps_cap,
        median_ms,
        p99_ms,
    };
    let (d, why) = diagnose(&f);
    x.diagnosis = d.into();
    x.reason = why;
    (x, f)
}

/// After a game (lib.rs, end-of-game thread): keeps a copy of vram-observed.json, and for VODKA
/// turns two games in a row with the same diagnosis into a proposal (or, in «automático», applies
/// its one step). Returns the new proposal, if any.
pub fn after_game(app_dir: &Path, paths: &Paths, profile: Profile, x: &SessionExtra, f: &Figures) -> Option<Proposal> {
    if paths.vodka {
        // VODKA rewrites it each game: Ocaso keeps the last one beside its own records.
        let src = crate::perf::vram_observed_path(paths, profile);
        if crate::perf::read_vram_observed(paths, profile).is_some() {
            let _ = std::fs::copy(&src, app_dir.join("vram-observed-last.json"));
        }
    }
    if !paths.vodka || x.diagnosis == "descartada" {
        return None;
    }
    let mut st = load(app_dir);
    let propose = decide(&st, &x.diagnosis, &x.settings_hash);
    st.last = Some((x.diagnosis.clone(), x.settings_hash.clone()));
    let mut out = None;
    if propose {
        let root = paths.root.to_string_lossy().into_owned();
        let cur = ini_map(paths, profile);
        let card = crate::hw_profiles::card();
        let pins = pinned(&st.history, &root, profile.key(), &cur);
        let ceiling: HashMap<String, String> = crate::hw_profiles::plan("calidad", &crate::hw_profiles::machine(0, 0)).map(|p| p.settings.into_iter().collect()).unwrap_or_default();
        let (changes, action) = if x.diagnosis == "shaders" { (vec![], "preparar_shaders".to_string()) } else { (next_step(&x.diagnosis, &cur, &card, &ceiling, &pins).unwrap_or_default(), String::new()) };
        if !changes.is_empty() || !action.is_empty() {
            let p = Proposal {
                id: stamp(),
                created: chrono::Local::now().format("%d/%m/%Y %H:%M").to_string(),
                root,
                profile: profile.key().into(),
                diagnosis: x.diagnosis.clone(),
                reason: x.reason.clone(),
                avg_fps: (f.avg_fps * 10.0).round() / 10.0,
                low_fps: (f.low_fps * 10.0).round() / 10.0,
                hitches: x.hitches_50,
                vram_pct: f.vram_share().map(|s| (s * 1000.0).round() / 10.0),
                changes,
                action,
            };
            if st.mode == "automatico" && !p.changes.is_empty() {
                if apply_changes(paths, profile, &p.changes).is_ok() {
                    st.history.push(Applied { id: p.id.clone(), when: p.created.clone(), root: p.root.clone(), profile: p.profile.clone(), diagnosis: p.diagnosis.clone(), changes: p.changes.clone(), auto: true, undone: false });
                    st.pending = None;
                    // The next game starts the count again with the new settings.
                    st.last = None;
                }
            } else {
                st.pending = Some(p.clone());
            }
            out = Some(p);
        }
    }
    trim(&mut st);
    let _ = save(app_dir, &st);
    out
}

fn trim(st: &mut State) {
    if st.history.len() > 40 {
        let n = st.history.len() - 40;
        st.history.drain(..n);
    }
}

/// Writes `changes` to settings.ini (checked against VODKA's table and the installed release;
/// settings.ini is copied first).
fn apply_changes(paths: &Paths, profile: Profile, changes: &[Change]) -> Res<usize> {
    let m: HashMap<String, String> = changes.iter().map(|c| (c.key.clone(), c.to.clone())).collect();
    crate::ini::write_settings(paths, profile, m)
}

/// Applies the pending proposal `id`.
pub fn apply(app_dir: &Path, paths: &Paths, id: &str) -> Res<Applied> {
    let mut st = load(app_dir);
    let p = st.pending.clone().filter(|p| p.id == id).ok_or("esa propuesta ya no está pendiente")?;
    if p.root != paths.root.to_string_lossy() {
        return Err("esa propuesta es de otro port: elígelo en «ports» para aplicarla".into());
    }
    if p.changes.is_empty() {
        return Err("esta propuesta no cambia ajustes: prepara los shaders en «diagnóstico»".into());
    }
    let profile = Profile::parse(&p.profile)?;
    // Only what is still as it was when Ocaso proposed it.
    let cur = ini_map(paths, profile);
    if let Some(c) = p.changes.iter().find(|c| cur.get(&c.key).map(String::as_str).unwrap_or("default") != c.from) {
        st.pending = None;
        let _ = save(app_dir, &st);
        return Err(format!("{} ha cambiado desde la propuesta: la descarto", c.key));
    }
    apply_changes(paths, profile, &p.changes)?;
    let a = Applied { id: p.id.clone(), when: chrono::Local::now().format("%d/%m/%Y %H:%M").to_string(), root: p.root, profile: p.profile, diagnosis: p.diagnosis, changes: p.changes, auto: false, undone: false };
    st.history.push(a.clone());
    st.pending = None;
    st.last = None;
    trim(&mut st);
    save(app_dir, &st)?;
    Ok(a)
}

/// Undoes the applied step `id`: only the keys still at the value Ocaso wrote go back. Returns
/// how many went back.
pub fn undo(app_dir: &Path, paths: &Paths, id: &str) -> Res<usize> {
    let mut st = load(app_dir);
    let i = st.history.iter().position(|a| a.id == id && !a.undone).ok_or("ese ajuste ya no se puede deshacer")?;
    let a = st.history[i].clone();
    if a.root != paths.root.to_string_lossy() {
        return Err("ese ajuste es de otro port: elígelo en «ports» para deshacerlo".into());
    }
    let profile = Profile::parse(&a.profile)?;
    let cur = ini_map(paths, profile);
    let back: Vec<Change> = a
        .changes
        .iter()
        .filter(|c| cur.get(&c.key).map(String::as_str).unwrap_or("default") == c.to)
        .map(|c| Change { key: c.key.clone(), from: c.to.clone(), to: c.from.clone() })
        .collect();
    let n = if back.is_empty() { 0 } else { apply_changes(paths, profile, &back)? };
    st.history[i].undone = true;
    st.last = None;
    save(app_dir, &st)?;
    Ok(n)
}

/// Drops the pending proposal; `never`: that diagnosis is not proposed again.
pub fn dismiss(app_dir: &Path, id: &str, never: bool) -> Res<()> {
    let mut st = load(app_dir);
    if let Some(p) = st.pending.clone().filter(|p| p.id == id) {
        if never && !st.muted.contains(&p.diagnosis) {
            st.muted.push(p.diagnosis);
        }
        st.pending = None;
    }
    save(app_dir, &st)
}

pub fn set_mode(app_dir: &Path, mode: &str) -> Res<()> {
    if !matches!(mode, "proponer" | "automatico" | "apagado") {
        return Err(format!("{mode} no es un modo del ajuste automático"));
    }
    let mut st = load(app_dir);
    st.mode = mode.into();
    if mode == "apagado" {
        st.pending = None;
    }
    save(app_dir, &st)
}

/// Lets a muted diagnosis be proposed again.
pub fn unmute(app_dir: &Path, diagnosis: &str) -> Res<()> {
    let mut st = load(app_dir);
    st.muted.retain(|m| m != diagnosis);
    save(app_dir, &st)
}

// ---------------------------------------------------------------------------------------------
// Time played
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PlayDay {
    /// "2026-12-19".
    pub day: String,
    pub port: String,
    pub version: String,
    pub minutes: f64,
    pub sessions: u32,
}

fn playtime_path(app_dir: &Path) -> PathBuf {
    app_dir.join("playtime.json")
}

pub fn playtime(app_dir: &Path) -> Vec<PlayDay> {
    std::fs::read_to_string(playtime_path(app_dir)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// Adds a game to the time played (every game counts, short ones too). Kept for 3 years.
pub fn add_playtime(app_dir: &Path, day: &str, port: &str, version: &str, minutes: f64) {
    let mut v = playtime(app_dir);
    add_to(&mut v, day, port, version, minutes);
    let _ = std::fs::create_dir_all(app_dir);
    let _ = crate::util::write_atomic(&playtime_path(app_dir), serde_json::to_string_pretty(&v).unwrap().as_bytes());
}

fn add_to(v: &mut Vec<PlayDay>, day: &str, port: &str, version: &str, minutes: f64) {
    if minutes <= 0.0 {
        return;
    }
    match v.iter_mut().find(|d| d.day == day && d.port == port && d.version == version) {
        Some(d) => {
            d.minutes = ((d.minutes + minutes) * 10.0).round() / 10.0;
            d.sessions += 1;
        }
        None => v.push(PlayDay { day: day.into(), port: port.into(), version: version.into(), minutes: (minutes * 10.0).round() / 10.0, sessions: 1 }),
    }
    v.sort_by(|a, b| a.day.cmp(&b.day).then(a.port.cmp(&b.port)).then(a.version.cmp(&b.version)));
    if v.len() > 3 * 366 * 2 {
        let n = v.len() - 3 * 366 * 2;
        v.drain(..n);
    }
}

// ---------------------------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------------------------

pub(crate) mod commands {
    use super::*;
    use crate::{blocking, paths, AppState};
    use tauri::State as TState;

    #[derive(Serialize)]
    pub struct View {
        pub mode: String,
        pub pending: Option<Proposal>,
        /// Newest first, the last 10.
        pub history: Vec<Applied>,
        pub muted: Vec<String>,
        /// The last game's diagnosis and why ("" before the first counted game).
        pub last: String,
    }

    #[tauri::command]
    pub(crate) fn autotune_status(state: TState<'_, AppState>) -> View {
        let st = load(&state.app_dir);
        View {
            mode: st.mode,
            pending: st.pending,
            history: st.history.into_iter().rev().take(10).collect(),
            muted: st.muted,
            last: st.last.map(|(d, _)| d).unwrap_or_default(),
        }
    }

    #[tauri::command]
    pub(crate) async fn autotune_apply(state: TState<'_, AppState>, id: String) -> Res<Applied> {
        let p = paths(&state)?;
        let dir = state.app_dir.clone();
        blocking(move || apply(&dir, &p, &id)).await
    }

    #[tauri::command]
    pub(crate) async fn autotune_undo(state: TState<'_, AppState>, id: String) -> Res<usize> {
        let p = paths(&state)?;
        let dir = state.app_dir.clone();
        blocking(move || undo(&dir, &p, &id)).await
    }

    #[tauri::command]
    pub(crate) fn autotune_dismiss(state: TState<'_, AppState>, id: String, never: bool) -> Res<()> {
        dismiss(&state.app_dir, &id, never)
    }

    #[tauri::command]
    pub(crate) fn autotune_set_mode(state: TState<'_, AppState>, mode: String) -> Res<()> {
        set_mode(&state.app_dir, &mode)
    }

    #[tauri::command]
    pub(crate) fn autotune_unmute(state: TState<'_, AppState>, diagnosis: String) -> Res<()> {
        unmute(&state.app_dir, &diagnosis)
    }

    #[tauri::command]
    pub(crate) fn playtime_days(state: TState<'_, AppState>) -> Vec<PlayDay> {
        playtime(&state.app_dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(vram: u32, rgen: Option<u32>) -> Card {
        Card { vendor: "nvidia".into(), name: "RTX".into(), rtx_gen: rgen, driver: None, driver_text: String::new(), vram_mb: vram }
    }
    fn good() -> Figures {
        Figures { minutes: 45.0, samples: 500, avg_fps: 59.5, low_fps: 58.0, gpu_busy: Some(70.0), peak_vram: Some(5000), vram_budget: Some(7000), fps_cap: Some(60), median_ms: Some(16.7), p99_ms: Some(20.0), ..Default::default() }
    }
    fn m(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn short_crashed_safe_and_first_games_are_left_out() {
        for f in [
            Figures { minutes: 9.0, ..good() },
            Figures { crashed: true, ..good() },
            Figures { safe: true, ..good() },
            Figures { first_after_update: true, ..good() },
            Figures { samples: 0, ..good() },
        ] {
            assert_eq!(diagnose(&f).0, "descartada");
        }
    }

    #[test]
    fn diagnoses() {
        assert_eq!(diagnose(&good()).0, "margen");
        // Memory: by share, pressure, samples over target or VODKA's alert.
        assert_eq!(diagnose(&Figures { peak_vram: Some(6900), ..good() }).0, "vram");
        assert_eq!(diagnose(&Figures { vram_pressure: Some(1), ..good() }).0, "vram");
        assert_eq!(diagnose(&Figures { vram_over_target: Some(2.5), ..good() }).0, "vram");
        assert_eq!(diagnose(&Figures { vram_over_target: Some(1.5), ..good() }).0, "margen");
        assert_eq!(diagnose(&Figures { alerts: vec!["Vram".into()], ..good() }).0, "vram");
        // Memory wins over shaders; shaders over the rest.
        assert_eq!(diagnose(&Figures { alerts: vec!["Shaders".into(), "Vram".into()], ..good() }).0, "vram");
        assert_eq!(diagnose(&Figures { alerts: vec!["Shaders".into()], avg_fps: 30.0, ..good() }).0, "shaders");
        // Low frame rate: who holds it back.
        assert_eq!(diagnose(&Figures { avg_fps: 41.0, low_fps: 30.0, gpu_busy: Some(60.0), ..good() }).0, "cpu");
        assert_eq!(diagnose(&Figures { avg_fps: 41.0, low_fps: 30.0, gpu_busy: Some(99.0), ..good() }).0, "gpu");
        assert_eq!(diagnose(&Figures { avg_fps: 41.0, low_fps: 30.0, gpu_busy: Some(90.0), ..good() }).0, "bien");
        assert_eq!(diagnose(&Figures { avg_fps: 41.0, low_fps: 30.0, gpu_busy: None, ..good() }).0, "bien");
        // Room only when steady, smooth and with memory to spare.
        assert_eq!(diagnose(&Figures { p99_ms: Some(30.0), ..good() }).0, "bien");
        assert_eq!(diagnose(&Figures { low_fps: 50.0, ..good() }).0, "bien");
        assert_eq!(diagnose(&Figures { peak_vram: Some(6000), ..good() }).0, "bien");
        // 120 fps cap: 100 fps is low.
        assert_eq!(diagnose(&Figures { fps_cap: Some(120), avg_fps: 100.0, low_fps: 90.0, gpu_busy: Some(98.0), ..good() }).0, "gpu");
        assert!(diagnose(&Figures { peak_vram: Some(6900), ..good() }).1.contains("VRAM al 99 %"));
    }

    #[test]
    fn vram_steps_follow_the_order() {
        let c8 = card(8151, Some(50));
        let none = HashMap::new();
        let s = |cur: &HashMap<String, String>, card: &Card, pins: &[String]| next_step("vram", cur, card, &none, pins).map(|v| v.iter().map(|c| format!("{}={}", c.key, c.to)).collect::<Vec<_>>().join(","));
        assert_eq!(s(&m(&[]), &c8, &[]).as_deref(), Some("texture_detail=1 level down"));
        assert_eq!(s(&m(&[("texture_detail", "1 level down")]), &c8, &[]).as_deref(), Some("texture_detail=2 levels down"));
        let low = m(&[("texture_detail", "2 levels down"), ("ray_reconstruction", "on"), ("neural_rendering", "on"), ("frame_warp", "on"), ("upscaler_mode", "quality")]);
        assert_eq!(s(&low, &c8, &[]).as_deref(), Some("ray_reconstruction=off"));
        // 12 GB keeps Ray Reconstruction.
        assert_eq!(s(&low, &card(12288, Some(40)), &[]).as_deref(), Some("neural_rendering=off"));
        let low2 = m(&[("texture_detail", "2 levels down"), ("frame_warp", "on"), ("upscaler_mode", "quality")]);
        assert_eq!(s(&low2, &c8, &[]).as_deref(), Some("frame_warp=off"));
        let low3 = m(&[("texture_detail", "2 levels down"), ("upscaler_mode", "quality")]);
        assert_eq!(s(&low3, &c8, &[]).as_deref(), Some("upscaler_mode=balanced"));
        // A key the player pinned is skipped.
        assert_eq!(s(&m(&[]), &c8, &["texture_detail".into()]).as_deref(), Some("upscaler_mode=ultra performance"));
        assert_eq!(s(&m(&[("texture_detail", "2 levels down"), ("upscaler_mode", "ultra performance")]), &c8, &[]), None);
        // From "default": the change says so.
        assert_eq!(next_step("vram", &m(&[]), &c8, &none, &[]).unwrap()[0].from, "default");
    }

    #[test]
    fn cpu_gpu_and_room_steps() {
        let c = card(12288, Some(40));
        let none = HashMap::new();
        let cpu = next_step("cpu", &m(&[]), &c, &none, &[]).unwrap();
        assert_eq!((cpu[0].key.as_str(), cpu[0].to.as_str()), ("draw_scale", "90%"));
        let cpu2 = next_step("cpu", &m(&[("draw_scale", "50%")]), &c, &none, &[]).unwrap();
        assert_eq!(cpu2.iter().map(|c| (c.key.as_str(), c.to.as_str())).collect::<Vec<_>>(), [("crowd_density", "85%"), ("traffic_density", "85%")]);
        let gpu = next_step("gpu", &m(&[("upscaler_mode", "quality")]), &c, &none, &[]).unwrap();
        assert_eq!(gpu[0].to, "balanced");
        // Already at the lightest mode: DLSS frame generation on an RTX 40.
        let gpu2 = next_step("gpu", &m(&[("upscaler_mode", "ultra performance"), ("frame_generation", "off")]), &c, &none, &[]).unwrap();
        assert_eq!((gpu2[0].key.as_str(), gpu2[0].to.as_str(), gpu2[1].to.as_str()), ("frame_generation", "2x", "dlss"));
        assert!(next_step("gpu", &m(&[("upscaler_mode", "ultra performance")]), &card(12288, Some(30)), &none, &[]).is_none());
        // Room: up one step, never past the quality profile.
        let ceiling = m(&[("texture_detail", "full"), ("upscaler_mode", "quality"), ("draw_scale", "100%")]);
        let up = next_step("margen", &m(&[("texture_detail", "1 level down")]), &c, &ceiling, &[]).unwrap();
        assert_eq!(up[0].to, "full");
        let up2 = next_step("margen", &m(&[("upscaler_mode", "performance")]), &c, &ceiling, &[]).unwrap();
        assert_eq!((up2[0].key.as_str(), up2[0].to.as_str()), ("upscaler_mode", "balanced"));
        let up3 = next_step("margen", &m(&[("upscaler_mode", "quality"), ("draw_scale", "80%")]), &c, &ceiling, &[]).unwrap();
        assert_eq!((up3[0].key.as_str(), up3[0].to.as_str()), ("draw_scale", "90%"));
        assert!(next_step("margen", &m(&[("upscaler_mode", "quality")]), &c, &ceiling, &[]).is_none());
        assert!(next_step("shaders", &m(&[]), &c, &ceiling, &[]).is_none());
    }

    #[test]
    fn two_games_in_a_row_and_what_the_player_changed() {
        let mut st = State::default();
        assert!(!decide(&st, "vram", "h1"), "one game is not enough");
        st.last = Some(("vram".into(), "h1".into()));
        assert!(decide(&st, "vram", "h1"));
        assert!(!decide(&st, "vram", "h2"), "different settings start again");
        assert!(!decide(&st, "cpu", "h1"));
        assert!(!decide(&st, "bien", "h1"));
        st.muted.push("vram".into());
        assert!(!decide(&st, "vram", "h1"));
        st.muted.clear();
        st.mode = "apagado".into();
        assert!(!decide(&st, "vram", "h1"));
        // Pinned: the player moved a key Ocaso had set.
        let hist = vec![Applied { id: "1".into(), root: "R".into(), profile: "main".into(), changes: vec![Change { key: "texture_detail".into(), from: "full".into(), to: "1 level down".into() }, Change { key: "draw_scale".into(), from: "default".into(), to: "90%".into() }], ..Default::default() }];
        let cur = m(&[("texture_detail", "full"), ("draw_scale", "90%")]);
        assert_eq!(pinned(&hist, "R", "main", &cur), ["texture_detail"]);
        assert!(pinned(&hist, "other", "main", &cur).is_empty());
        let mut undone = hist.clone();
        undone[0].undone = true;
        assert!(pinned(&undone, "R", "main", &cur).is_empty());
        // The digest only covers VODKA's keys and their order does not matter.
        assert_eq!(settings_hash(&m(&[("draw_scale", "90%"), ("texture_detail", "full")])), settings_hash(&m(&[("texture_detail", "full"), ("draw_scale", "90%"), ("not_vodka", "x")])));
        assert_ne!(settings_hash(&m(&[("draw_scale", "90%")])), settings_hash(&m(&[("draw_scale", "80%")])));
    }

    #[test]
    fn apply_undo_and_respect_hand_changes_on_a_real_file() {
        let d = std::env::temp_dir().join(format!("ocaso-autotune-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let root = d.join("vodka");
        std::fs::create_dir_all(root.join("shader-replace")).unwrap();
        std::fs::write(root.join("vodka.exe"), b"MZ").unwrap();
        let paths = Paths::new(root.to_str().unwrap()).unwrap();
        let ini = paths.settings_ini(Profile::Main);
        std::fs::create_dir_all(ini.parent().unwrap()).unwrap();
        std::fs::write(&ini, "[picture]\n; full, 1 level down, 2 levels down\ntexture_detail = full\n; 50%, 60%, 70%, 80%, 90%, 100%\ndraw_scale = default\n").unwrap();
        let app = d.join("app");
        crate::util::TEST_IGNORE_RUNNING_GAME.store(true, std::sync::atomic::Ordering::SeqCst);
        let mut st = State::default();
        let p = Proposal { id: "p1".into(), root: paths.root.to_string_lossy().into_owned(), profile: "main".into(), diagnosis: "vram".into(), changes: vec![Change { key: "texture_detail".into(), from: "full".into(), to: "1 level down".into() }], ..Default::default() };
        st.pending = Some(p);
        save(&app, &st).unwrap();
        let a = apply(&app, &paths, "p1").unwrap();
        assert!(std::fs::read_to_string(&ini).unwrap().contains("texture_detail = 1 level down"));
        assert!(load(&app).pending.is_none());
        // Undo puts it back.
        assert_eq!(undo(&app, &paths, &a.id).unwrap(), 1);
        assert!(std::fs::read_to_string(&ini).unwrap().contains("texture_detail = full"));
        assert!(undo(&app, &paths, &a.id).is_err(), "once");
        // A hand change after Ocaso's: undo leaves it.
        let mut st = load(&app);
        st.pending = Some(Proposal { id: "p2".into(), root: paths.root.to_string_lossy().into_owned(), profile: "main".into(), diagnosis: "vram".into(), changes: vec![Change { key: "texture_detail".into(), from: "full".into(), to: "1 level down".into() }], ..Default::default() });
        save(&app, &st).unwrap();
        apply(&app, &paths, "p2").unwrap();
        crate::ini::write_settings(&paths, Profile::Main, m(&[("texture_detail", "2 levels down")])).unwrap();
        assert_eq!(undo(&app, &paths, "p2").unwrap(), 0);
        assert!(std::fs::read_to_string(&ini).unwrap().contains("texture_detail = 2 levels down"));
        // A proposal whose starting value moved is dropped, not applied.
        let mut st = load(&app);
        st.pending = Some(Proposal { id: "p3".into(), root: paths.root.to_string_lossy().into_owned(), profile: "main".into(), diagnosis: "vram".into(), changes: vec![Change { key: "texture_detail".into(), from: "full".into(), to: "1 level down".into() }], ..Default::default() });
        save(&app, &st).unwrap();
        assert!(apply(&app, &paths, "p3").unwrap_err().contains("ha cambiado"));
        // Dismiss for good mutes the diagnosis.
        let mut st = load(&app);
        st.pending = Some(Proposal { id: "p4".into(), diagnosis: "cpu".into(), ..Default::default() });
        save(&app, &st).unwrap();
        dismiss(&app, "p4", true).unwrap();
        assert_eq!(load(&app).muted, ["cpu"]);
        set_mode(&app, "automatico").unwrap();
        assert!(set_mode(&app, "loco").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn time_played_adds_up_by_day_port_and_version() {
        let mut v = vec![];
        add_to(&mut v, "2026-12-19", "VODKA", "v0.8.1", 30.0);
        add_to(&mut v, "2026-12-19", "VODKA", "v0.8.1", 12.5);
        add_to(&mut v, "2026-12-19", "VODKA", "v0.8.0", 5.0);
        add_to(&mut v, "2026-12-18", "LarpCity", "", 60.0);
        add_to(&mut v, "2026-12-18", "LarpCity", "", 0.0);
        assert_eq!(v.len(), 3);
        assert_eq!((v[0].day.as_str(), v[0].port.as_str()), ("2026-12-18", "LarpCity"));
        let d = v.iter().find(|d| d.version == "v0.8.1").unwrap();
        assert_eq!((d.minutes, d.sessions), (42.5, 2));
    }
}
