//! VODKA 0.7.5's settings, as Ocaso shows, checks and writes them.
//!
//! Two kinds:
//! - the game's own 36 options of the "Picture" page (VODKA `crates/larp-game/src/settings.rs`,
//!   table `SETTINGS`, lines 396-833). All but `resolution` live in `data\7952987A\settings.ini`;
//!   `resolution` is given at the launch alone, through `LARP_RESOLUTION` (settings.rs:307-312).
//! - the launch options VODKA's own launcher keeps in `launcher-config.json` and turns into
//!   environment variables or arguments (`launcher/src-tauri/src/config.rs:80-160`,
//!   `process/environment.rs:344-481`). Ocaso keeps the ones it offers in
//!   `<VODKA>\enhanced\vodka-launch.ini`; `launch_additions` turns them into what `vodka.exe` gets.
//!
//! Only data comes from VODKA (keys, values, defaults, variables, where each lives); the
//! explanations the interface shows are Ocaso's own (src/labels.ts).

use crate::ini::{read_text, set_values, simple_map, IniOption};
use crate::runtimes::Card;
use crate::util::{backup_file, write_atomic, Paths, Profile, Res};
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Cat {
    Pantalla,
    Calidad,
    Upscaling,
    FrameGen,
    Latencia,
    RayTracing,
    CpuStreaming,
    Memoria,
    Experimental,
}

/// Where a value is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Store {
    /// settings.ini of the profile (F10 writes the same file).
    Ini,
    /// Ocaso's launch file: an environment variable or an argument at the next start.
    Launch,
}

/// When a change reaches the game (settings.rs:238-260).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum When {
    Now,
    Reset,
    Start,
}

pub struct Def {
    pub key: &'static str,
    pub cat: Cat,
    pub store: Store,
    /// The values offered, as the file writes them. "default" is always accepted too.
    pub values: &'static [&'static str],
    /// What "default" does: one of `values` when VODKA documents its own default
    /// (settings.rs:99-123), "" when it leaves the game's own value, "auto" when VODKA picks by card.
    pub default: &'static str,
    /// The variable that sets the same thing (it wins over settings.ini).
    pub env: Option<&'static str>,
    pub when: When,
    /// Off (or left as the game has it) until the player asks for it.
    pub experimental: bool,
    /// Where VODKA 0.7.5 defines it.
    pub src: &'static str,
}

const SWITCH: &[&str] = &["off", "on"];
const DRAW_SCALE: &[&str] = &["20%", "30%", "40%", "50%", "60%", "70%", "80%", "90%", "100%", "125%", "150%"];
const DENSITY: &[&str] = &["0%", "10%", "25%", "40%", "50%", "65%", "75%", "85%", "100%", "125%", "150%"];
const FOV: &[&str] = &[
    "70", "71", "72", "73", "74", "75", "76", "77", "78", "79", "80", "81", "82", "83", "84", "85", "86", "87", "88", "89", "90", "91", "92",
    "93", "94", "95", "96", "97", "98", "99", "100", "101", "102", "103", "104", "105", "106", "107", "108", "109", "110", "111", "112",
    "113", "114", "115", "116", "117", "118", "119", "120",
];
const GAMMA: &[&str] = &[
    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16", "17", "18", "19", "20", "21", "22", "23", "24",
    "25", "26", "27", "28", "29", "30",
];
/// settings.rs:413-425.
pub const RESOLUTIONS: &[&str] =
    &["3840x2400", "3840x2160", "3440x1440", "2560x1600", "2560x1440", "1920x1200", "1920x1080", "1680x1050", "1664x936", "1280x800", "1280x720"];

const fn d(
    key: &'static str,
    cat: Cat,
    values: &'static [&'static str],
    default: &'static str,
    env: Option<&'static str>,
    when: When,
    src: &'static str,
) -> Def {
    Def { key, cat, store: Store::Ini, values, default, env, when, experimental: false, src }
}
const fn exp(mut x: Def) -> Def {
    x.experimental = true;
    x
}
const fn launch(mut x: Def) -> Def {
    x.store = Store::Launch;
    x
}

use Cat::*;
use When::*;

pub const DEFS: &[Def] = &[
    // ----- the 36 options of the Picture page, in VODKA's order -----
    launch(d("resolution", Pantalla, RESOLUTIONS, "", Some("LARP_RESOLUTION"), Start, "settings.rs:397-428")),
    d("display_mode", Pantalla, &["borderless", "windowed"], "borderless", Some("LARP_DISPLAY_MODE"), Now, "settings.rs:429-438"),
    d("hdr", Pantalla, SWITCH, "off", Some("LARP_HDR"), Start, "settings.rs:439-448"),
    d("frame_rate", Pantalla, &["20", "30", "40", "60"], "", Some("LARP_FRAME_RATE"), Now, "settings.rs:449-461"),
    d("upscaler", Upscaling, &["off", "dlss", "fsr", "xess"], "auto", Some("LARP_UPSCALER"), Reset, "settings.rs:462-471"),
    d("upscaler_mode", Upscaling, &["native", "ultra quality", "quality", "balanced", "performance", "ultra performance"], "performance", Some("LARP_UPSCALER_SCALE"), Reset, "settings.rs:472-488"),
    d("upscaler_sharpening", Upscaling, &["off", "0.1", "0.2", "0.3", "0.4", "0.5", "0.6", "0.7", "0.8", "0.9", "1"], "0.2", Some("LARP_SHARPENING"), Now, "settings.rs:489-510"),
    d("upscaler_sharpener", Upscaling, &["rcas", "cas"], "rcas", Some("LARP_SHARPENER"), Now, "settings.rs:511-520"),
    d("ray_reconstruction", RayTracing, SWITCH, "off", Some("LARP_RR"), Now, "settings.rs:521-530"),
    exp(d("neural_rendering", Experimental, SWITCH, "off", None, Now, "settings.rs:531-540")),
    exp(d("neural_rendering_scale", Experimental, &["100%", "75%", "50%", "25%"], "100%", None, Now, "settings.rs:541-550")),
    d("frame_generation", FrameGen, &["off", "2x", "3x", "4x"], "off", Some("LARP_FRAME_GENERATION"), Now, "settings.rs:551-560"),
    d("frame_generator", FrameGen, &["dlss", "fsr", "xess"], "auto", Some("LARP_FRAME_GENERATOR"), Now, "settings.rs:561-570"),
    d("reflex", Latencia, &["off", "on", "boost"], "on", Some("LARP_REFLEX"), Now, "settings.rs:571-580"),
    exp(d("frame_warp", Latencia, SWITCH, "off", None, Now, "settings.rs:581-590")),
    exp(d("frame_warp_reach", Latencia, &["1.0", "1.5", "1.9", "2.5", "3.0", "4.0"], "1.9", Some("LARP_FRAME_WARP_MAX_DEG"), Now, "settings.rs:591-600")),
    d("texture_detail", Memoria, &["full", "1 level down", "2 levels down"], "full", Some("LARP_TEXTURE_DETAIL"), Now, "settings.rs:601-610"),
    exp(d("depth_of_field", Calidad, SWITCH, "on", Some("LARP_DEPTH_OF_FIELD"), Start, "settings.rs:611-620")),
    d("first_person", Pantalla, SWITCH, "off", Some("LARP_FIRST_PERSON"), Now, "settings.rs:621-630"),
    d("first_person_fov", Pantalla, FOV, "", None, Now, "settings.rs:631-646"),
    exp(d("vignette", Calidad, SWITCH, "on", Some("LARP_VIGNETTE"), Start, "settings.rs:647-656")),
    exp(d("aim_vignette", Calidad, SWITCH, "on", Some("LARP_AIM_VIGNETTE"), Start, "settings.rs:657-666")),
    exp(d("dark_edges", Calidad, SWITCH, "on", Some("LARP_DARK_EDGES"), Start, "settings.rs:667-676")),
    exp(d("heat_haze", Calidad, SWITCH, "on", Some("LARP_HEAT_HAZE"), Start, "settings.rs:677-686")),
    d("draw_scale", CpuStreaming, DRAW_SCALE, "100%", Some("LARP_DRAW_SCALE"), Now, "settings.rs:687-696"),
    d("crowd_density", CpuStreaming, DENSITY, "100%", Some("LARP_CROWD_DENSITY"), Now, "settings.rs:697-706"),
    d("traffic_density", CpuStreaming, DENSITY, "100%", Some("LARP_TRAFFIC_DENSITY"), Now, "settings.rs:707-716"),
    d("scaling_mode", Upscaling, &["1/1", "1/2", "2/3", "3/4", "4/5", "5/6", "7/8", "9/10", "11/12", "14/15", "29/30"], "", None, Reset, "settings.rs:717-739"),
    d("taa", Calidad, &["0", "1", "2"], "", None, Reset, "settings.rs:740-750"),
    d("motion_blur", Calidad, SWITCH, "", None, Reset, "settings.rs:751-761"),
    d("motion_blur_limit", Calidad, &["4", "8", "12", "16", "24", "32"], "", None, Now, "settings.rs:762-773"),
    d("motion_blur_scale", Calidad, &["0.25", "0.5", "0.75", "1", "1.5", "2"], "", None, Now, "settings.rs:774-783"),
    d("gamma", Pantalla, GAMMA, "", None, Now, "settings.rs:784-802"),
    d("sync_interval", Pantalla, &["1", "2", "3", "4"], "", None, Reset, "settings.rs:803-813"),
    exp(d("rain_fix", Experimental, SWITCH, "launcher", None, Now, "settings.rs:814-823")),
    d("panel_scale", Pantalla, &["75%", "100%", "125%", "150%", "200%"], "100%", Some("LARP_PANEL_SCALE"), Now, "settings.rs:824-833"),
    // ----- launch options of VODKA's launcher (config.rs:80-160), at the next start -----
    exp(launch(d("rainFix", Experimental, SWITCH, "off", Some("LARP_RAIN_FIX"), Start, "config.rs:107-108,149; environment.rs:440-444"))),
    exp(launch(d("weatherFix", Experimental, SWITCH, "off", Some("LARP_WEATHER_FIX"), Start, "config.rs:106,148; environment.rs:437-439"))),
    launch(d("allowTearing", Latencia, SWITCH, "on", Some("LARP_NO_TEARING"), Start, "config.rs:103,145; environment.rs:428-430")),
    launch(d("vsync", Latencia, SWITCH, "off", Some("LARP_VSYNC"), Start, "config.rs:104,146; environment.rs:431-433")),
    launch(d("asyncCompute", CpuStreaming, SWITCH, "on", Some("LARP_ASYNC_COMPUTE"), Start, "config.rs:105,147; environment.rs:434-436")),
    // 0 lets the game choose by the CPU's threads; else 5 to 8 (config.rs:93-94,352-353).
    launch(d("subrenderWorkers", CpuStreaming, &["auto", "5", "6", "7", "8"], "auto", Some("LARP_SUBRENDER_WORKERS"), Start, "config.rs:94,136,352; environment.rs:408-412")),
    launch(d("dlssPreset", Upscaling, &["M", "L", "K", "J", "E", "D", "C", "B", "A"], "", Some("LARP_DLSS_PRESET"), Start, "config.rs:89,132,311-317; environment.rs:394-396")),
    // VODKA takes any finite number (config.rs:343-346); Ocaso offers these.
    launch(d("mipBias", Calidad, &["-1", "-0.5", "0", "0.5", "1"], "", Some("LARP_MIP_BIAS"), Start, "config.rs:92,135,343; environment.rs:367-369")),
    // VODKA takes any positive number of MB (config.rs:355-363); Ocaso offers these.
    launch(d("cardBudget", Memoria, &["4096", "5120", "6144", "7168", "8192", "10240", "12288", "16384", "20480", "24576"], "", None, Start, "config.rs:85,128,355; environment.rs:474-481 (--card-budget)")),
    launch(d("keptMipsMb", Memoria, &["256", "512", "1024", "2048", "4096"], "", Some("LARP_KEPT_MIPS_MB"), Start, "config.rs:86,129; environment.rs:462-464")),
    launch(d("dstorageCacheGb", Memoria, &["16", "32", "64", "128", "256"], "", Some("LARP_DSTORAGE_CACHE_GB"), Start, "config.rs:116,156,364-369; environment.rs:465-467")),
];

/// The 36 options of VODKA's Picture page (the first entries of `DEFS`).
#[cfg(test)]
pub const GAME_OPTIONS: usize = 36;

pub fn def(key: &str) -> Option<&'static Def> {
    DEFS.iter().find(|d| d.key == key)
}

/// `v` is a value `def` accepts.
pub fn accepts(def: &Def, v: &str) -> bool {
    v == "default" || def.values.contains(&v)
}

// ---------- the launch file ----------

pub fn launch_file(paths: &Paths) -> PathBuf {
    paths.enhanced().join("vodka-launch.ini")
}

/// Ocaso's launch options for this VODKA: every key of `DEFS` stored at launch, "default" when unset.
pub fn read_launch(paths: &Paths) -> HashMap<String, String> {
    let mut out: HashMap<String, String> =
        DEFS.iter().filter(|d| d.store == Store::Launch).map(|d| (d.key.to_string(), "default".to_string())).collect();
    if let Ok(t) = read_text(&launch_file(paths)) {
        for (k, v) in simple_map(&t) {
            // Checked again on reading: a value edited by hand that VODKA does not accept stays
            // at its default instead of reaching an environment variable or --card-budget.
            if let Some(d) = def(&k).filter(|d| d.store == Store::Launch && accepts(d, &v)) {
                out.insert(d.key.to_string(), v);
            }
        }
    }
    out
}

pub fn write_launch(paths: &Paths, changes: &HashMap<String, String>) -> Res<usize> {
    for (k, v) in changes {
        let d = def(k).filter(|d| d.store == Store::Launch).ok_or_else(|| format!("{k} no es una opción de arranque de VODKA"))?;
        if !accepts(d, v) {
            return Err(format!("{v} no es un valor válido de {k}"));
        }
    }
    let now = read_launch(paths);
    let changed: HashMap<String, String> = changes.iter().filter(|(k, v)| now.get(*k) != Some(v)).map(|(k, v)| (k.clone(), v.clone())).collect();
    if changed.is_empty() {
        return Ok(0);
    }
    let p = launch_file(paths);
    let text = read_text(&p).unwrap_or_else(|_| {
        "; Ocaso: VODKA's launch options (what its own launcher keeps in launcher-config.json).\n; Each one becomes an environment variable or an argument when Ocaso starts vodka.exe.\n".into()
    });
    std::fs::create_dir_all(paths.enhanced()).map_err(crate::util::err("crear la carpeta enhanced"))?;
    backup_file(paths, &p, "vodka")?;
    write_atomic(&p, set_values(&text, &changed, true).as_bytes())?;
    Ok(changed.len())
}

/// What Ocaso's launch options and settings.ini add to `vodka.exe`'s start, for `launch::plan`.
#[derive(Debug, Default, Serialize, PartialEq)]
pub struct LaunchAdditions {
    /// Variables to set.
    pub env: Vec<(String, String)>,
    /// Variables to leave unset (an earlier default of Ocaso's must not stay).
    pub unset: Vec<String>,
    /// Arguments that go before the `--` that ends vodka.exe's own.
    pub args: Vec<String>,
}

/// The environment and arguments VODKA's launcher would give for these options
/// (environment.rs:312-330, 344-347, 367-369, 394-396, 408-412, 428-444, 462-467, 474-481).
/// `launch` is `read_launch`; `ini` reads a key of the profile's settings.ini ("default" if absent).
pub fn additions_from(launch: &HashMap<String, String>, ini: &dyn Fn(&str) -> String) -> LaunchAdditions {
    let get = |k: &str| launch.get(k).cloned().unwrap_or_else(|| "default".into());
    let mut a = LaunchAdditions::default();
    let mut set = |k: &str, v: &str| a.env.push((k.to_string(), v.to_string()));
    let r = get("resolution");
    if r != "default" {
        set("LARP_RESOLUTION", &r);
    }
    if get("rainFix") == "on" {
        set("LARP_RAIN_FIX", "1");
    }
    if get("weatherFix") == "on" {
        set("LARP_WEATHER_FIX", "1");
    }
    if get("allowTearing") == "off" {
        set("LARP_NO_TEARING", "1");
    }
    if get("vsync") == "on" {
        set("LARP_VSYNC", "1");
    }
    if get("asyncCompute") == "off" {
        set("LARP_ASYNC_COMPUTE", "0");
    }
    let w = get("subrenderWorkers");
    let workers_auto = !["5", "6", "7", "8"].contains(&w.as_str());
    if !workers_auto {
        set("LARP_SUBRENDER_WORKERS", &w);
    }
    for (key, var) in [("dlssPreset", "LARP_DLSS_PRESET"), ("mipBias", "LARP_MIP_BIAS"), ("keptMipsMb", "LARP_KEPT_MIPS_MB"), ("dstorageCacheGb", "LARP_DSTORAGE_CACHE_GB")] {
        let v = get(key);
        if v != "default" {
            set(var, &v);
        }
    }
    // XeSS frame generation is told its multiplier at start (environment.rs:312-330).
    if ini("frame_generator") == "xess" {
        let mult = match ini("frame_generation").as_str() {
            "2x" => Some("2"),
            "3x" => Some("3"),
            "4x" => Some("4"),
            _ => None,
        };
        if let Some(m) = mult {
            set("LARP_XESS_FG", m);
        }
    }
    if workers_auto {
        a.unset.push("LARP_SUBRENDER_WORKERS".into());
    }
    let cb = get("cardBudget");
    if cb != "default" {
        a.args.push("--card-budget".into());
        a.args.push(cb);
    }
    a
}

/// For the Agent building vodka.exe's start (`launch::plan`): Ocaso's launch options for this
/// VODKA and the profile's settings.ini, as environment variables, variables to clear and
/// arguments (before `--`).
pub fn launch_additions(paths: &Paths, profile: Profile) -> LaunchAdditions {
    let launch = read_launch(paths);
    let ini = ini_values(paths, profile);
    additions_from(&launch, &|k| ini.get(k).cloned().unwrap_or_else(|| "default".into()))
}

fn ini_values(paths: &Paths, profile: Profile) -> HashMap<String, String> {
    crate::ini::read_settings(paths, profile).map(|o| o.into_iter().map(|o| (o.key, o.value)).collect()).unwrap_or_default()
}

// ---------- checks ----------

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Issue {
    /// "error" (refused when saving), "warn" (allowed, with a warning) or "info".
    pub level: &'static str,
    pub code: &'static str,
    pub keys: Vec<&'static str>,
    /// Spanish, for the interface (English in src/i18n/en/vodka-graphics.ts).
    pub text: String,
}

fn issue(level: &'static str, code: &'static str, keys: &[&'static str], text: impl Into<String>) -> Issue {
    Issue { level, code, keys: keys.to_vec(), text: text.into() }
}

/// What "default" and "auto" come to on this card: the upscaler and frame generator VODKA picks
/// (settings.rs:102,113, launcher/src/runtimePlan.ts:33-37).
pub fn provider(v: &str, card: &Card) -> String {
    match v {
        "default" | "auto" => if card.nvidia() || card.vendor.is_empty() { "dlss".into() } else { "fsr".into() },
        other => other.into(),
    }
}

fn known(card: &Card) -> bool {
    !card.vendor.is_empty()
}

fn rtx(card: &Card) -> bool {
    card.nvidia() && card.rtx_gen.is_some()
}

/// The combinations VODKA refuses or warns about, for the values `v` gives ("default" when unset).
pub fn check(v: &dyn Fn(&str) -> String, card: &Card) -> Vec<Issue> {
    let mut out = vec![];
    let up_raw = v("upscaler");
    let up = provider(&up_raw, card);
    let up_on = up != "off";
    let rgen = v("frame_generation");
    let fg_on = !matches!(rgen.as_str(), "default" | "off");
    let fg = provider(&v("frame_generator"), card);
    let multi = matches!(rgen.as_str(), "3x" | "4x");

    if up_raw == "dlss" && known(card) && !rtx(card) {
        out.push(issue("error", "up_dlss_card", &["upscaler"], "DLSS necesita una NVIDIA RTX. Elige FSR o XeSS."));
    }
    if up_raw == "xess" || (fg_on && fg == "xess") {
        out.push(issue("info", "xess_runtime", &["upscaler", "frame_generator"], "XeSS necesita el componente Intel XeSS (en «componentes»)."));
    }
    if fg_on && !up_on {
        out.push(issue("error", "fg_needs_upscaler", &["frame_generation", "upscaler"], "La generación de frames necesita escalado DLSS, FSR o XeSS."));
    }
    if fg_on && fg == "fsr" && multi {
        out.push(issue("error", "fg_fsr_2x", &["frame_generation", "frame_generator"], "FSR solo genera 2×. Para 3× o 4× hace falta DLSS (o XeSS en Intel Arc)."));
    }
    if fg_on && fg == "xess" && multi && known(card) && card.vendor != "intel" {
        out.push(issue("error", "fg_xess_arc", &["frame_generation", "frame_generator"], "XeSS genera 2× en NVIDIA y AMD; 3× y 4× solo en Intel Arc."));
    }
    if fg_on && fg == "dlss" && known(card) {
        if !card.nvidia() {
            out.push(issue("error", "fg_dlss_card", &["frame_generator"], "La generación de frames DLSS es de NVIDIA RTX. Elige FSR o XeSS."));
        } else if card.rtx_gen.unwrap_or(0) < 40 {
            out.push(issue("warn", "fg_dlss_old", &["frame_generator"], "Tu gráfica no tiene la generación de frames de DLSS (RTX 40 o más nueva): VODKA usará FSR en su lugar."));
        } else if multi && card.rtx_gen == Some(40) {
            out.push(issue("warn", "fg_dlss_multi", &["frame_generation"], "DLSS 3× y 4× son de las RTX 50. En una RTX 40, el launcher de VODKA usa MFG-Unlocker, que Ocaso no instala: quédate en 2×."));
        }
    }
    if fg_on {
        out.push(issue("info", "fg_rendered", &["frame_generation"], "Con generación de frames, parte de los fps que ves son generados: el juego responde al ritmo de los renderizados."));
    }

    let warp = v("frame_warp") == "on";
    if warp {
        if known(card) && !rtx(card) {
            out.push(issue("error", "fw_card", &["frame_warp"], "Reflex 2 Frame Warp necesita una NVIDIA RTX."));
        }
        if !up_on {
            out.push(issue("error", "fw_upscaler", &["frame_warp", "upscaler"], "Reflex 2 Frame Warp necesita escalado DLSS, FSR o XeSS."));
        }
        if fg_on && matches!(fg.as_str(), "fsr" | "xess") {
            out.push(issue("error", "fw_fg", &["frame_warp", "frame_generator"], "Reflex 2 Frame Warp funciona solo o con la generación de frames DLSS (2×, 3× o 4×); con la de FSR o XeSS se queda en pausa."));
        }
        out.push(issue("warn", "fw_experimental", &["frame_warp"], "Experimental: mueve la imagen 3D hacia donde apuntas justo antes de mostrarla. Puede verse un borde estirado al girar rápido."));
    }
    let reach: f64 = v("frame_warp_reach").parse().unwrap_or(1.9);
    if warp && reach > 1.9 {
        out.push(issue("warn", "fw_reach_high", &["frame_warp_reach"], "Por encima de 1,9° Frame Warp deja su modo más limpio: más bordes emborronados."));
    }

    let nr = v("neural_rendering") == "on";
    if nr {
        if !up_on {
            out.push(issue("error", "nr_upscaler", &["neural_rendering", "upscaler"], "Neural Rendering necesita escalado DLSS, FSR o XeSS."));
        }
        match (card.nvidia(), card.rtx_gen) {
            _ if !known(card) => {}
            (true, Some(g)) if (20..=50).contains(&g) => {
                match card.driver {
                    Some(d) if d < crate::runtimes::NR_MIN_DRIVER => out.push(issue("error", "nr_driver", &["neural_rendering"], format!("Neural Rendering pide el driver 610.88 o más nuevo; tienes el {}.", card.driver_text))),
                    None => out.push(issue("warn", "nr_driver_unknown", &["neural_rendering"], "No he podido leer la versión del driver: Neural Rendering pide la 610.88 o más nueva.")),
                    _ => {}
                }
            }
            _ => out.push(issue("error", "nr_card", &["neural_rendering"], "Neural Rendering necesita una NVIDIA RTX 20, 30, 40 o 50.")),
        }
        let scale = v("neural_rendering_scale");
        let vram_gb = card.vram_mb as f64 / 1024.0;
        if card.vram_mb > 0 && vram_gb < 9.0 && scale != "25%" {
            out.push(issue("warn", "nr_vram_8", &["neural_rendering_scale"], "Con 8 GB de VRAM o menos, Neural Rendering al 25 % es lo que menos memoria pide; a más resolución puede llenarla."));
        }
        out.push(issue("warn", "nr_cost", &["neural_rendering"], "Experimental: Neural Rendering baja los fps y usa más VRAM."));
    }

    if v("ray_reconstruction") == "on" && up != "dlss" {
        out.push(issue("error", "rr_upscaler", &["ray_reconstruction", "upscaler"], "Ray Reconstruction solo funciona con escalado DLSS."));
    }
    if matches!(v("reflex").as_str(), "on" | "boost") && known(card) && !card.nvidia() {
        out.push(issue("info", "reflex_nvidia", &["reflex"], "NVIDIA Reflex solo hace efecto en gráficas NVIDIA."));
    }
    let vram_gb = card.vram_mb as f64 / 1024.0;
    if card.vram_mb > 0 && vram_gb < 7.0 && matches!(v("texture_detail").as_str(), "default" | "full") {
        out.push(issue("warn", "tex_vram", &["texture_detail"], "Con menos de 7 GB de VRAM, VODKA aconseja texturas dos niveles por debajo."));
    }
    out
}

/// Refuses `changes` (settings.ini keys) when a value is not VODKA's or when they bring an error
/// `check` did not report before them. A conflict already in the file can always be switched off.
pub fn check_ini_changes(opts: &[IniOption], changes: &HashMap<String, String>, card: &Card) -> Res<()> {
    for (k, v) in changes {
        if let Some(d) = def(k) {
            if d.store != Store::Ini {
                return Err(format!("{k} no va en settings.ini: se da al arrancar"));
            }
            if !accepts(d, v) {
                return Err(format!("{v} no es un valor válido de {k} en VODKA 0.7.5"));
            }
        }
    }
    let before = |k: &str| opts.iter().find(|o| o.key == k).map(|o| o.value.clone()).unwrap_or_else(|| "default".into());
    let after = |k: &str| changes.get(k).cloned().unwrap_or_else(|| before(k));
    let had: Vec<&str> = check(&before, card).iter().filter(|i| i.level == "error").map(|i| i.code).collect();
    let new: Vec<String> = check(&after, card).into_iter().filter(|i| i.level == "error" && !had.contains(&i.code)).map(|i| i.text).collect();
    if new.is_empty() { Ok(()) } else { Err(new.join(" ")) }
}

// ---------- for the other parts of Ocaso ----------

/// The problems of a profile's current settings (errors and warnings), for the check before playing.
pub fn issues_for(paths: &Paths, profile: Profile, card: &Card) -> Vec<Issue> {
    let ini = ini_values(paths, profile);
    check(&|k| ini.get(k).cloned().unwrap_or_else(|| "default".into()), card)
}

/// The runtime components the profile's current settings need and are not verified, for the check
/// before playing (Agent 3's pre-flight): empty when everything they use is in place.
pub fn missing_for(paths: &Paths, profile: Profile, card: &Card) -> Vec<crate::runtimes::Need> {
    let ini = ini_values(paths, profile);
    crate::runtimes::needs(&paths.root, &|k| ini.get(k).cloned().unwrap_or_else(|| "default".into()), card).into_iter().filter(|n| !n.ready).collect()
}

/// What the last game's log says about Frame Warp (larp-gpu framewarp.rs:283-291, 1448-1540, 1616).
#[derive(Debug, Serialize, PartialEq)]
pub struct WarpLog {
    /// "running" (NGX feature created), "failed", "no_dll", "seen" (mentioned, nothing conclusive).
    pub state: &'static str,
    pub lines: Vec<String>,
}

pub fn frame_warp_log(text: &str) -> Option<WarpLog> {
    let lines: Vec<String> = text.lines().filter(|l| l.contains("frame warp") || l.contains("nvngx_latewarp")).map(|l| l.trim().to_string()).collect();
    if lines.is_empty() {
        return None;
    }
    let any = |s: &str| lines.iter().any(|l| l.contains(s));
    let state = if any("failed") {
        "failed"
    } else if any("not found") {
        "no_dll"
    } else if any("feature 15 created") || any("backend initialized") {
        "running"
    } else {
        "seen"
    };
    let tail = lines[lines.len().saturating_sub(4)..].to_vec();
    Some(WarpLog { state, lines: tail })
}

pub fn frame_warp_last(paths: &Paths) -> Option<WarpLog> {
    crate::perf::read_log_text(paths).and_then(|(t, _)| frame_warp_log(&t))
}

/// One option, for the interface.
#[derive(Serialize)]
pub struct DefView {
    pub key: &'static str,
    pub category: Cat,
    pub store: Store,
    pub values: Vec<&'static str>,
    pub default: &'static str,
    pub env: Option<&'static str>,
    pub when: When,
    pub experimental: bool,
    pub src: &'static str,
}

pub fn defs_view() -> Vec<DefView> {
    DEFS.iter()
        .map(|d| DefView { key: d.key, category: d.cat, store: d.store, values: d.values.to_vec(), default: d.default, env: d.env, when: d.when, experimental: d.experimental, src: d.src })
        .collect()
}

/// The Tauri commands of the VODKA graphics and components pages.
pub(crate) mod commands {
    use super::*;
    use crate::hw_profiles::{self, Change, Machine, Plan};
    use crate::runtimes::{self, Need, Status};
    use crate::util::Profile;
    use crate::{blocking, paths, AppState};
    use tauri::{Emitter, State};

    fn vodka_paths(state: &State<AppState>) -> Res<Paths> {
        let p = paths(state)?;
        if !p.vodka {
            return Err("esta página es para VODKA: elige un VODKA en «ports»".into());
        }
        Ok(p)
    }

    #[derive(Serialize)]
    pub struct ProfileView {
        pub plan: Plan,
        pub changes: Vec<Change>,
        /// Why it cannot be applied as is ("" when it can).
        pub error: String,
    }

    #[derive(Serialize)]
    pub struct GraphicsView {
        pub defs: Vec<DefView>,
        /// settings.ini values ("" error when the file does not exist yet).
        pub ini: HashMap<String, String>,
        pub ini_error: String,
        pub launch: HashMap<String, String>,
        pub console: String,
        pub machine: Machine,
        pub issues: Vec<Issue>,
        pub needs: Vec<Need>,
        pub profiles: Vec<ProfileView>,
        pub warp: Option<WarpLog>,
    }

    #[tauri::command]
    pub(crate) async fn vodka_graphics(state: State<'_, AppState>, profile: String, width: u32, height: u32) -> Res<GraphicsView> {
        let p = vodka_paths(&state)?;
        let prof = Profile::parse(&profile)?;
        let console = state.cfg.lock().unwrap().console.clone();
        blocking(move || {
            let (ini, ini_error) = match crate::ini::read_settings(&p, prof) {
                Ok(o) => (o.into_iter().map(|o| (o.key, o.value)).collect::<HashMap<_, _>>(), String::new()),
                Err(e) => (HashMap::new(), e),
            };
            let launch = read_launch(&p);
            let mut machine = hw_profiles::machine(width, height);
            if let Some((w, h)) = launch.get("resolution").and_then(|r| r.split_once('x')) {
                if let (Ok(w), Ok(h)) = (w.parse(), h.parse()) {
                    (machine.width, machine.height) = (w, h);
                }
            }
            let get = |k: &str| ini.get(k).cloned().unwrap_or_else(|| "default".into());
            let issues = check(&get, &machine.card);
            let needs = runtimes::needs(&p.root, &get, &machine.card);
            let profiles = hw_profiles::plans(&machine)
                .into_iter()
                .map(|plan| {
                    let changes = hw_profiles::diff(&plan, &ini, &launch, &console);
                    let error = hw_profiles::validate(&plan, &machine.card).err().unwrap_or_default();
                    ProfileView { plan, changes, error }
                })
                .collect();
            Ok(GraphicsView { defs: defs_view(), ini, ini_error, launch, console, machine, issues, needs, profiles, warp: frame_warp_last(&p) })
        })
        .await
    }

    /// The problems of a set of settings.ini values (unsaved edits included), on this card.
    #[tauri::command]
    pub(crate) async fn vodka_check(values: HashMap<String, String>) -> Res<Vec<Issue>> {
        blocking(move || {
            let card = hw_profiles::card();
            Ok(check(&|k| values.get(k).cloned().unwrap_or_else(|| "default".into()), &card))
        })
        .await
    }

    #[tauri::command]
    pub(crate) async fn vodka_set_launch(state: State<'_, AppState>, changes: HashMap<String, String>) -> Res<usize> {
        let p = vodka_paths(&state)?;
        blocking(move || write_launch(&p, &changes)).await
    }

    /// Writes a profile's settings.ini values and launch options (the console is set by the page,
    /// through set_config). Everything is checked before anything is written.
    #[tauri::command]
    pub(crate) async fn vodka_apply_profile(state: State<'_, AppState>, profile: String, id: String, width: u32, height: u32) -> Res<usize> {
        let p = vodka_paths(&state)?;
        let prof = Profile::parse(&profile)?;
        blocking(move || {
            let machine = hw_profiles::machine(width, height);
            let plan = hw_profiles::plan(&id, &machine)?;
            hw_profiles::validate(&plan, &machine.card)?;
            let launch: HashMap<String, String> = plan.launch.iter().cloned().collect();
            for (k, v) in &launch {
                if !def(k).is_some_and(|d| d.store == Store::Launch && accepts(d, v)) {
                    return Err(format!("{v} no es un valor válido de {k}"));
                }
            }
            let ini: HashMap<String, String> = plan.settings.iter().cloned().collect();
            let n = crate::ini::write_settings(&p, prof, ini)?;
            Ok(n + write_launch(&p, &launch)?)
        })
        .await
    }

    #[derive(Serialize)]
    pub struct RuntimesView {
        pub card: Card,
        pub items: Vec<Status>,
        pub needs: Vec<Need>,
    }

    #[tauri::command]
    pub(crate) async fn vodka_runtimes(state: State<'_, AppState>, profile: String, signatures: bool) -> Res<RuntimesView> {
        let p = vodka_paths(&state)?;
        let prof = Profile::parse(&profile)?;
        blocking(move || {
            let card = hw_profiles::card();
            let items = runtimes::CATALOG.iter().map(|c| runtimes::status(&p.root, c, &card, signatures)).collect();
            let ini = ini_values(&p, prof);
            let needs = runtimes::needs(&p.root, &|k| ini.get(k).cloned().unwrap_or_else(|| "default".into()), &card);
            Ok(RuntimesView { card, items, needs })
        })
        .await
    }

    /// install (also repair and update), remove or restore one component.
    #[tauri::command]
    pub(crate) async fn vodka_runtime_action(app: tauri::AppHandle, state: State<'_, AppState>, id: String, action: String) -> Res<String> {
        let p = vodka_paths(&state)?;
        blocking(move || match action.as_str() {
            "install" => runtimes::install(&p.root, &id, |done, total, stage| {
                let _ = app.emit("runtime-progress", (done, total, stage.to_string()));
            }),
            "remove" => runtimes::remove(&p.root, &id),
            "restore" => runtimes::restore(&p.root, &id),
            _ => Err("acción desconocida".into()),
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(vendor: &str, rgen: Option<u32>, driver: &str, vram: u32) -> Card {
        Card { vendor: vendor.into(), name: String::new(), rtx_gen: rgen, driver: crate::runtimes::driver_number(driver), driver_text: driver.into(), vram_mb: vram }
    }
    fn vals(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> String {
        move |k: &str| pairs.iter().find(|(a, _)| *a == k).map(|(_, v)| v.to_string()).unwrap_or("default".into())
    }
    fn codes(i: Vec<Issue>, level: &str) -> Vec<&'static str> {
        i.into_iter().filter(|i| i.level == level).map(|i| i.code).collect()
    }

    #[test]
    fn table_is_vodkas() {
        assert_eq!(DEFS[..GAME_OPTIONS].iter().filter(|d| d.store == Store::Ini).count(), 35);
        assert_eq!(DEFS[0].key, "resolution");
        assert_eq!(DEFS[GAME_OPTIONS - 1].key, "panel_scale");
        for (n, d) in DEFS.iter().enumerate() {
            assert!(DEFS[n + 1..].iter().all(|o| o.key != d.key), "{}", d.key);
            assert!(d.default.is_empty() || d.default == "auto" || d.default == "launcher" || d.values.contains(&d.default), "{}", d.key);
            assert!(!d.src.is_empty());
        }
        let reach = def("frame_warp_reach").unwrap();
        assert_eq!(reach.values, ["1.0", "1.5", "1.9", "2.5", "3.0", "4.0"]);
        assert_eq!(reach.default, "1.9");
        assert_eq!(def("neural_rendering_scale").unwrap().values, ["100%", "75%", "50%", "25%"]);
        // Every category has real options.
        for c in [Pantalla, Calidad, Upscaling, FrameGen, Latencia, RayTracing, CpuStreaming, Memoria, Experimental] {
            assert!(DEFS.iter().any(|d| d.cat == c), "{c:?}");
        }
    }

    #[test]
    fn experimental_features_start_off() {
        for d in DEFS.iter().filter(|d| d.experimental) {
            match d.key {
                // Screen effects: the experiment is leaving them out; default keeps the game's look.
                "depth_of_field" | "vignette" | "aim_vignette" | "dark_edges" | "heat_haze" => assert_eq!(d.default, "on"),
                // Follows the launch option, itself off.
                "rain_fix" => assert_eq!(d.default, "launcher"),
                "frame_warp_reach" => assert_eq!(d.default, "1.9"),
                "neural_rendering_scale" => assert_eq!(d.default, "100%"),
                _ => assert_eq!(d.default, "off", "{}", d.key),
            }
        }
        assert!(additions_from(&HashMap::new(), &|_| "default".into()).env.is_empty());
    }

    #[test]
    fn values_out_of_range_are_refused() {
        let reach = def("frame_warp_reach").unwrap();
        assert!(accepts(reach, "1.9") && accepts(reach, "default"));
        for bad in ["0.5", "4.5", "5", "1,9", ""] {
            assert!(!accepts(reach, bad), "{bad}");
        }
        assert!(!accepts(def("neural_rendering_scale").unwrap(), "30%"));
        assert!(!accepts(def("subrenderWorkers").unwrap(), "4"));
        let opts = vec![IniOption { section: "picture".into(), key: "frame_warp_reach".into(), value: "default".into(), title: String::new(), about: String::new(), values: vec![], range: None, takes_effect: String::new(), env: None }];
        let mut ch = HashMap::new();
        ch.insert("frame_warp_reach".to_string(), "6.0".to_string());
        assert!(check_ini_changes(&opts, &ch, &card("nvidia", Some(50), "621.24", 8151)).is_err());
        ch.insert("frame_warp_reach".to_string(), "2.5".to_string());
        assert!(check_ini_changes(&opts, &ch, &card("nvidia", Some(50), "621.24", 8151)).is_ok());
    }

    #[test]
    fn incompatible_combinations() {
        let rtx50 = card("nvidia", Some(50), "621.24", 8151);
        let rtx30 = card("nvidia", Some(30), "566.36", 12288);
        let amd = card("amd", None, "", 16384);
        // Frame Warp: with DLSS FG yes, with FSR or XeSS FG no.
        assert!(codes(check(&vals(&[("frame_warp", "on"), ("frame_generation", "4x"), ("frame_generator", "dlss")]), &rtx50), "error").is_empty());
        assert_eq!(codes(check(&vals(&[("frame_warp", "on"), ("frame_generation", "2x"), ("frame_generator", "fsr")]), &rtx50), "error"), ["fw_fg"]);
        assert!(codes(check(&vals(&[("frame_warp", "on"), ("frame_generation", "2x"), ("frame_generator", "xess")]), &rtx50), "error").contains(&"fw_fg"));
        assert!(codes(check(&vals(&[("frame_warp", "on"), ("upscaler", "off")]), &rtx50), "error").contains(&"fw_upscaler"));
        assert!(codes(check(&vals(&[("frame_warp", "on")]), &amd), "error").contains(&"fw_card"));
        // Frame Warp off: no complaint about the generator.
        assert!(codes(check(&vals(&[("frame_generation", "2x"), ("frame_generator", "fsr")]), &rtx50), "error").is_empty());
        // FSR is 2x only; XeSS above 2x only on Arc.
        assert!(codes(check(&vals(&[("frame_generation", "3x"), ("frame_generator", "fsr")]), &amd), "error").contains(&"fg_fsr_2x"));
        assert!(codes(check(&vals(&[("frame_generation", "4x"), ("frame_generator", "xess")]), &amd), "error").contains(&"fg_xess_arc"));
        // Neural Rendering: upscaler, card, driver.
        assert!(codes(check(&vals(&[("neural_rendering", "on"), ("upscaler", "off")]), &rtx50), "error").contains(&"nr_upscaler"));
        assert!(codes(check(&vals(&[("neural_rendering", "on")]), &rtx30), "error").contains(&"nr_driver"));
        assert!(codes(check(&vals(&[("neural_rendering", "on")]), &amd), "error").contains(&"nr_card"));
        assert!(codes(check(&vals(&[("neural_rendering", "on"), ("neural_rendering_scale", "100%")]), &rtx50), "warn").contains(&"nr_vram_8"));
        assert!(!codes(check(&vals(&[("neural_rendering", "on"), ("neural_rendering_scale", "25%")]), &rtx50), "warn").contains(&"nr_vram_8"));
        // Ray Reconstruction is DLSS's; DLSS is RTX's.
        assert!(codes(check(&vals(&[("ray_reconstruction", "on"), ("upscaler", "fsr")]), &rtx50), "error").contains(&"rr_upscaler"));
        assert!(codes(check(&vals(&[("upscaler", "dlss")]), &amd), "error").contains(&"up_dlss_card"));
        // Defaults are never an error.
        for c in [&rtx50, &rtx30, &amd] {
            assert!(codes(check(&vals(&[]), c), "error").is_empty());
        }
    }

    #[test]
    fn saving_refuses_new_conflicts_but_lets_old_ones_be_switched_off() {
        let rtx50 = card("nvidia", Some(50), "621.24", 8151);
        let opt = |k: &str, v: &str| IniOption { section: "picture".into(), key: k.into(), value: v.into(), title: String::new(), about: String::new(), values: vec![], range: None, takes_effect: String::new(), env: None };
        let clean = vec![opt("frame_warp", "off"), opt("frame_generation", "2x"), opt("frame_generator", "fsr")];
        let mut ch = HashMap::new();
        ch.insert("frame_warp".to_string(), "on".to_string());
        let e = check_ini_changes(&clean, &ch, &rtx50).unwrap_err();
        assert!(e.contains("Frame Warp"));
        // A file that already has the conflict: changing something else is fine, and so is turning it off.
        let saved = vec![opt("frame_warp", "on"), opt("frame_generation", "2x"), opt("frame_generator", "fsr")];
        let mut other = HashMap::new();
        other.insert("gamma".to_string(), "16".to_string());
        assert!(check_ini_changes(&saved, &other, &rtx50).is_ok());
        let mut off = HashMap::new();
        off.insert("frame_warp".to_string(), "off".to_string());
        assert!(check_ini_changes(&saved, &off, &rtx50).is_ok());
        // resolution is given at launch, never written to settings.ini.
        let mut res = HashMap::new();
        res.insert("resolution".to_string(), "1920x1080".to_string());
        assert!(check_ini_changes(&clean, &res, &rtx50).is_err());
    }

    #[test]
    fn launch_options_become_what_vodkas_launcher_gives() {
        let mut l = HashMap::new();
        for (k, v) in [("resolution", "1920x1080"), ("rainFix", "on"), ("allowTearing", "off"), ("subrenderWorkers", "auto"), ("cardBudget", "6144"), ("keptMipsMb", "default")] {
            l.insert(k.to_string(), v.to_string());
        }
        let ini = |k: &str| match k { "frame_generator" => "xess".to_string(), "frame_generation" => "2x".to_string(), _ => "default".to_string() };
        let a = additions_from(&l, &ini);
        let has = |k: &str, v: &str| a.env.iter().any(|(a, b)| a == k && b == v);
        assert!(has("LARP_RESOLUTION", "1920x1080") && has("LARP_RAIN_FIX", "1") && has("LARP_NO_TEARING", "1") && has("LARP_XESS_FG", "2"));
        assert!(!a.env.iter().any(|(k, _)| k == "LARP_KEPT_MIPS_MB" || k == "LARP_SUBRENDER_WORKERS"));
        assert_eq!(a.unset, ["LARP_SUBRENDER_WORKERS"]);
        assert_eq!(a.args, ["--card-budget", "6144"]);
        l.insert("subrenderWorkers".into(), "6".into());
        assert!(additions_from(&l, &|_| "default".into()).env.contains(&("LARP_SUBRENDER_WORKERS".into(), "6".into())));
    }

    #[test]
    fn launch_file_round_trip() {
        let root = std::env::temp_dir().join(format!("ocaso-vodka-launch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("shader-replace")).unwrap();
        std::fs::write(root.join("vodka.exe"), b"").unwrap();
        let paths = Paths::new(&root.to_string_lossy()).unwrap();
        assert_eq!(read_launch(&paths).get("rainFix").map(String::as_str), Some("default"));
        let mut ch = HashMap::new();
        ch.insert("rainFix".to_string(), "on".to_string());
        assert_eq!(write_launch(&paths, &ch).unwrap(), 1);
        assert_eq!(read_launch(&paths).get("rainFix").map(String::as_str), Some("on"));
        ch.insert("rainFix".to_string(), "sometimes".to_string());
        assert!(write_launch(&paths, &ch).is_err());
        let mut bad = HashMap::new();
        bad.insert("frame_warp".to_string(), "on".to_string());
        assert!(write_launch(&paths, &bad).is_err(), "settings.ini keys are not launch options");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn frame_warp_state_from_the_log() {
        let log = "INFO larp_gpu::framewarp: frame warp: NVIDIA Reflex 2 NGX backend initialized (feature 15, 4-matrix gather path)\nINFO frame warp (Reflex 2): NGX feature 15 created width=1920 height=1080\n";
        assert_eq!(frame_warp_log(log).unwrap().state, "running");
        assert_eq!(frame_warp_log("WARN frame warp (Reflex 2): CreateFeature(15) failed").unwrap().state, "failed");
        assert!(frame_warp_log("nothing here").is_none());
    }
}
