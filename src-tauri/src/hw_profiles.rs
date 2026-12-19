//! Graphics profiles for VODKA computed from the real machine: maximum FPS, maximum performance,
//! balanced, maximum quality, low latency, experimental and PS5 Pro.
//!
//! Every value is one of VODKA's own (vodka_settings::DEFS), but the PS5 Pro detail, which VODKA
//! 0.8 keeps in the [untested] part of settings.ini (only written where the file has the key). The starting points are VODKA's
//! presets (launcher/src/graphics-presets.ts:14-18: upscaling mode, textures, draw distance,
//! crowds and traffic, blur), its advice for the card's memory (launcher/src-tauri/src/pcsetup.rs:
//! 219-232: Series S up to 10 GB, textures two levels down below 7 GB) and the provider rules of
//! its runtime plan (launcher/src/runtimePlan.ts:33-37). Ocaso adds the resolution, the CPU's
//! threads and the RAM, and keeps every profile free of the combinations VODKA refuses.

use crate::runtimes::{driver_number, Card, NR_MIN_DRIVER};
use crate::util::{hidden_command, Res};
use crate::vodka_settings::{check, def, Store};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::OnceLock;

/// What the profiles are computed from.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Machine {
    pub cpu: String,
    pub threads: u32,
    pub ram_mb: u64,
    pub card: Card,
    pub laptop: bool,
    /// The game's output size (the screen, or the resolution chosen at launch).
    pub width: u32,
    pub height: u32,
}

pub const PROFILES: &[&str] = &["maxfps", "rendimiento", "equilibrado", "calidad", "latencia", "experimental", "ps5pro"];

/// VODKA 0.8's PS5 Pro console profile: Series X plus these detail values of the [untested]
/// settings (key names and values from VODKA 0.8.1 launcher/src/graphics-presets.ts:26-75).
pub const PS5_PRO_DETAIL: &[(&str, &str)] = &[
    ("bvh_quality", "ultra"),
    ("rt_directional_shadows", "low"),
    ("rt_lod_light_shadows", "on"),
    ("rt_dynamic_shadows", "on"),
    ("global_illumination_quality", "high"),
    ("reflection_quality", "high"),
    ("mirror_quality", "high"),
    ("directional_shadow_quality", "high"),
    ("local_shadow_quality", "high"),
    ("shadow_soft_shadows", "high"),
    ("directional_screen_space_shadow_quality", "2"),
    ("lighting_quality", "high"),
    ("particle_quality", "high"),
    ("subsurface_scatter_quality", "high"),
    ("tessellation", "high"),
    ("texture_quality", "high"),
    ("volumetrics_quality", "medium"),
    ("water_quality", "high"),
    ("async_compute_enabled", "on"),
    ("damage_models_enabled", "on"),
    ("decal_quality", "high"),
    ("decoration_resolution_shift", "0"),
    ("deepsurface_quality", "high"),
    ("fur_display_quality", "high"),
    ("hair_gpu_memory_budget", "high"),
    ("hair_simulation_quality", "high"),
    ("texture_streaming_quality", "medium"),
    ("ped_max_texture_quality", "high"),
    ("ped_prop_max_texture_quality", "high"),
    ("pom_quality", "high"),
    ("shadow_alpha_shadow_quality", "high"),
    ("shadow_alpha_tinted_shadows", "on"),
    ("shadow_grass_shadows", "high"),
    ("shadow_long_shadows", "on"),
    ("shadow_particle_shadows", "on"),
    ("tree_tessellation_enabled", "off"),
    ("vehicle_max_texture_quality", "ultra"),
    ("vehicle_hd_count", "2"),
    ("volumetrics_lighting_quality", "medium"),
    ("volumetrics_raymarch_resolution_unclamped", "on"),
    ("water_lighting_quality", "high"),
    ("water_simulation_quality", "high"),
    ("water_surface_wave_sim_quality", "high"),
    ("weapon_max_texture_quality", "medium"),
    ("map_msaa", "on"),
    ("vrs_enabled", "on"),
    ("timecycle_quality", "medium"),
];

/// Below this much VRAM VODKA marks PS5 Pro as needing more memory (graphics-presets.ts:145-148).
pub const PS5_PRO_MIN_VRAM_MB: u32 = 11 * 1024 + 512;

#[derive(Clone, Debug, Serialize)]
pub struct Plan {
    pub id: &'static str,
    /// settings.ini values.
    pub settings: Vec<(String, String)>,
    /// Ocaso's launch options for VODKA (vodka-launch.ini).
    pub launch: Vec<(String, String)>,
    /// Ocaso's console setting: "s" (Series S) or "x" (Series X).
    pub console: &'static str,
    /// [untested] values of settings.ini (PS5 Pro), written only where the file has the key.
    #[serde(default)]
    pub untested: Vec<(String, String)>,
    /// Why, in Spanish (English in src/i18n/en/vodka-graphics.ts).
    pub notes: Vec<String>,
}

/// "RTX 5070" → 50, "RTX 4090" → 40, "RTX 3060" → 30, "RTX 2080" → 20.
pub fn rtx_generation(name: &str) -> Option<u32> {
    let up = name.to_uppercase();
    let i = up.find("RTX ")?;
    let num: String = up[i + 4..].chars().take_while(|c| c.is_ascii_digit()).collect();
    let rgen = num.get(0..2)?.parse::<u32>().ok()? / 10 * 10;
    (20..=50).contains(&rgen).then_some(rgen)
}

pub fn vendor_of(name: &str) -> &'static str {
    let up = name.to_uppercase();
    if up.contains("NVIDIA") || up.contains("GEFORCE") || up.contains("RTX") {
        "nvidia"
    } else if up.contains("AMD") || up.contains("RADEON") {
        "amd"
    } else if up.contains("INTEL") || up.contains(" ARC") {
        "intel"
    } else {
        "other"
    }
}

/// The graphics cards Windows knows, with their memory, from the display class in the registry
/// (qwMemorySize is exact past 4 GB, unlike Win32_VideoController).
fn registry_cards() -> Vec<(String, u64, String)> {
    let script = r#"Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0*' -ErrorAction SilentlyContinue | ForEach-Object { "$($_.DriverDesc)|$($_.'HardwareInformation.qwMemorySize')|$($_.DriverVersion)" }"#;
    let Ok(out) = hidden_command("powershell").args(["-NoProfile", "-NonInteractive", "-Command", script]).output() else { return vec![] };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| {
            let mut f = l.trim().split('|');
            let name = f.next()?.trim().to_string();
            let mem = f.next().and_then(|m| m.trim().parse::<u64>().ok()).unwrap_or(0);
            let drv = f.next().unwrap_or("").trim().to_string();
            (!name.is_empty()).then_some((name, mem, drv))
        })
        .collect()
}

/// The card VODKA will use: nvidia-smi for NVIDIA (name, memory, driver as NVIDIA numbers it),
/// else the display adapter with the most memory.
pub fn detect_card() -> Card {
    let hw = crate::system::hardware();
    if let Some(g) = hw.gpus.iter().max_by_key(|g| g.vram_mb) {
        return Card {
            vendor: "nvidia".into(),
            name: g.name.clone(),
            rtx_gen: rtx_generation(&g.name),
            driver: driver_number(&g.driver),
            driver_text: g.driver.clone(),
            vram_mb: g.vram_mb,
        };
    }
    let best = registry_cards().into_iter().filter(|(n, _, _)| vendor_of(n) != "other").max_by_key(|(_, m, _)| *m);
    match best {
        Some((name, mem, drv)) => Card {
            vendor: vendor_of(&name).into(),
            rtx_gen: None,
            driver: None,
            driver_text: drv,
            vram_mb: (mem / 1_048_576) as u32,
            name,
        },
        None => Card::default(),
    }
}

/// The card, read once per session (nvidia-smi and the registry take a moment).
pub fn card() -> Card {
    static CARD: OnceLock<Card> = OnceLock::new();
    CARD.get_or_init(detect_card).clone()
}

pub fn machine(width: u32, height: u32) -> Machine {
    let hw = crate::system::hardware();
    let card = card();
    Machine {
        laptop: card.name.to_lowercase().contains("laptop"),
        cpu: hw.cpu,
        threads: hw.cores as u32,
        ram_mb: hw.ram_mb,
        card,
        width,
        height,
    }
}

fn gb(mb: u32) -> f64 {
    mb as f64 / 1024.0
}

/// The profile `id` for `m`.
pub fn plan(id: &str, m: &Machine) -> Res<Plan> {
    let id: &'static str = PROFILES.iter().find(|p| **p == id).ok_or_else(|| format!("{id} no es un perfil"))?;
    let c = &m.card;
    let vram = gb(c.vram_mb);
    let known_vram = c.vram_mb > 0;
    let rtx = c.nvidia() && c.rtx_gen.is_some();
    let rgen = c.rtx_gen.unwrap_or(0);
    let pixels = m.width as u64 * m.height as u64;
    let uhd = pixels >= 3840 * 2160 * 9 / 10;
    let mut s: Vec<(String, String)> = vec![];
    let mut l: Vec<(String, String)> = vec![];
    let mut notes: Vec<String> = vec![];
    let mut set = |k: &str, v: &str| s.push((k.into(), v.into()));

    // Upscaler and generator: DLSS on an RTX, FSR on any other card (runtimePlan.ts:33-37).
    // DLSS frame generation needs an RTX 40 or newer; older cards use FSR's.
    let upscaler = if rtx { "dlss" } else { "fsr" };
    let fg_provider = if rtx && rgen >= 40 { "dlss" } else { "fsr" };
    set("upscaler", upscaler);

    // Upscaling mode: VODKA's per profile (0.8.1 graphics-presets.ts:13-22), one step lighter at 4K.
    let mode = match id {
        "maxfps" => if uhd { "ultra performance" } else { "performance" },
        "rendimiento" => if uhd { "ultra performance" } else { "performance" },
        "equilibrado" | "experimental" => if uhd { "balanced" } else { "quality" },
        "latencia" => if uhd { "performance" } else { "balanced" },
        _ => {
            if vram >= 11.0 && (rgen >= 40 || (!c.nvidia() && vram >= 15.5)) && !uhd {
                "native"
            } else {
                "quality"
            }
        }
    };
    set("upscaler_mode", mode);

    // Frame generation: 2x as VODKA's presets; none for low latency.
    let fg_on = id != "latencia";
    if fg_on {
        set("frame_generation", "2x");
        set("frame_generator", fg_provider);
        notes.push("fg_generated".into());
    } else {
        set("frame_generation", "off");
        notes.push("latency_no_fg".into());
    }
    if c.nvidia() {
        set("reflex", if id == "latencia" { "boost" } else { "on" });
    }

    // Textures: the card's memory first (pcsetup.rs:219-232), then the profile.
    let texture = if known_vram && vram < 7.0 {
        "2 levels down"
    } else if matches!(id, "rendimiento" | "maxfps") || (known_vram && vram < 9.0 && matches!(id, "latencia" | "experimental")) {
        "1 level down"
    } else {
        "full"
    };
    set("texture_detail", texture);
    if known_vram && vram < 9.0 {
        notes.push("vram_8".into());
    }

    // World: VODKA's draw distance and density per profile (graphics-presets.ts:15-17); a smaller
    // world for CPUs with few threads, and the quality profile's longer reach only with the memory for it.
    let few_threads = m.threads > 0 && m.threads < 12;
    let low_ram = m.ram_mb > 0 && m.ram_mb < 16 * 1024 - 512;
    let (mut draw, mut density) = match id {
        // VODKA 0.8's Max FPS (graphics-presets.ts:14-15): 50 % draw distance, 40 % density.
        "maxfps" => ("50%", "40%"),
        "rendimiento" => ("80%", "65%"),
        "calidad" => (if known_vram && vram < 11.0 { "100%" } else { "125%" }, "100%"),
        _ => ("100%", "100%"),
    };
    if few_threads && !matches!(id, "calidad" | "maxfps" | "ps5pro") {
        draw = "80%";
        density = "65%";
        notes.push("few_threads".into());
    }
    if low_ram && id != "maxfps" {
        density = "65%";
        notes.push("low_ram".into());
    }
    set("draw_scale", draw);
    set("crowd_density", density);
    set("traffic_density", density);
    let blur = if matches!(id, "rendimiento" | "latencia" | "maxfps") { "off" } else { "default" };
    set("motion_blur", blur);
    set("depth_of_field", blur);

    // Experimental: everything VODKA marks experimental that this machine can run, nothing else.
    let mut warp = "off";
    let mut nr = "off";
    if id == "experimental" {
        if rtx {
            warp = "on";
            notes.push("warp_on".into());
            if fg_provider != "dlss" {
                // Frame Warp pauses with FSR's frame generation: leave generation off on RTX 20/30.
                s.retain(|(k, _)| k != "frame_generation" && k != "frame_generator");
                s.push(("frame_generation".into(), "off".into()));
                notes.retain(|n| n != "fg_generated");
                notes.push("warp_no_fsr_fg".into());
            }
            let driver_ok = c.driver.is_some_and(|d| d >= NR_MIN_DRIVER);
            if vram >= 10.0 && driver_ok {
                nr = "on";
                s.push(("neural_rendering_scale".into(), "25%".into()));
                notes.push("nr_on".into());
            } else if !driver_ok {
                notes.push("nr_driver".into());
            } else {
                notes.push("nr_vram".into());
            }
        }
        l.push(("rainFix".into(), "on".into()));
    }
    s.push(("frame_warp".into(), warp.into()));
    s.push(("neural_rendering".into(), nr.into()));
    if id != "experimental" {
        l.push(("rainFix".into(), "default".into()));
    }

    // Series S up to 10 GB (pcsetup.rs:225-231); Series X only for maximum quality with more.
    // PS5 Pro is Series X plus its detail (graphics-presets.ts:85-102), Ray Reconstruction and
    // Reflex Boost on NVIDIA (lines 91-95).
    let mut untested = vec![];
    let console = if id == "ps5pro" {
        untested = PS5_PRO_DETAIL.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        if rtx {
            s.retain(|(k, _)| k != "reflex");
            s.push(("reflex".into(), "boost".into()));
            s.push(("ray_reconstruction".into(), "on".into()));
        }
        if known_vram && c.vram_mb < PS5_PRO_MIN_VRAM_MB {
            notes.push("ps5pro_vram".into());
        }
        notes.push("ps5pro_untested".into());
        "x"
    } else if id == "calidad" && (!known_vram || vram >= 11.0) {
        "x"
    } else {
        "s"
    };
    if m.laptop {
        notes.push("laptop".into());
    }
    Ok(Plan { id, settings: s, launch: l, console, untested, notes })
}

pub fn plans(m: &Machine) -> Vec<Plan> {
    PROFILES.iter().filter_map(|p| plan(p, m).ok()).collect()
}

/// One value a profile would change.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Change {
    pub key: String,
    pub store: Store,
    pub from: String,
    pub to: String,
}

/// What applying `plan` would change from the current values (settings.ini, launch file, console).
pub fn diff(plan: &Plan, ini: &HashMap<String, String>, launch: &HashMap<String, String>, console: &str) -> Vec<Change> {
    let mut out = vec![];
    let cur = |m: &HashMap<String, String>, k: &str| m.get(k).cloned().unwrap_or_else(|| "default".into());
    for (k, v) in &plan.settings {
        let from = cur(ini, k);
        if &from != v {
            out.push(Change { key: k.clone(), store: Store::Ini, from, to: v.clone() });
        }
    }
    for (k, v) in &plan.launch {
        let from = cur(launch, k);
        if &from != v {
            out.push(Change { key: k.clone(), store: Store::Launch, from, to: v.clone() });
        }
    }
    for (k, v) in &plan.untested {
        // Only what this settings.ini has: the rest is not written.
        if let Some(from) = ini.get(k).filter(|from| *from != v) {
            out.push(Change { key: k.clone(), store: Store::Ini, from: from.clone(), to: v.clone() });
        }
    }
    if console != plan.console {
        out.push(Change { key: "console".into(), store: Store::Launch, from: console.into(), to: plan.console.into() });
    }
    out
}

/// The [untested] values of `plan` this settings.ini has (the others are left out).
pub fn untested_present(plan: &Plan, ini: &HashMap<String, String>) -> Vec<(String, String)> {
    plan.untested.iter().filter(|(k, _)| ini.contains_key(k)).cloned().collect()
}

/// The values of `plan` are all VODKA's and bring no error `check` knows.
pub fn validate(plan: &Plan, card: &Card) -> Res<()> {
    for (k, v) in plan.settings.iter().chain(plan.launch.iter()) {
        let d = def(k).ok_or_else(|| format!("{k} no es un ajuste de VODKA"))?;
        if !crate::vodka_settings::accepts(d, v) {
            return Err(format!("{v} no es un valor de {k}"));
        }
    }
    let map: HashMap<&str, &str> = plan.settings.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let errors: Vec<String> =
        check(&|k| map.get(k).map(|v| v.to_string()).unwrap_or_else(|| "default".into()), card).into_iter().filter(|i| i.level == "error").map(|i| i.text).collect();
    if errors.is_empty() { Ok(()) } else { Err(errors.join(" ")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nvidia(name: &str, vram: u32, driver: &str) -> Card {
        Card { vendor: "nvidia".into(), name: name.into(), rtx_gen: rtx_generation(name), driver: driver_number(driver), driver_text: driver.into(), vram_mb: vram }
    }

    /// The user's PC: Ryzen AI 9 HX 370, RTX 5070 Laptop 8 GB, 32 GB, 1080p.
    fn reference() -> Machine {
        Machine { cpu: "AMD Ryzen AI 9 HX 370 w/ Radeon 890M".into(), threads: 24, ram_mb: 31864, card: nvidia("NVIDIA GeForce RTX 5070 Laptop GPU", 8151, "621.24"), laptop: true, width: 1920, height: 1080 }
    }
    fn rtx3060() -> Machine {
        Machine { cpu: "AMD Ryzen 5 5600X 6-Core Processor".into(), threads: 12, ram_mb: 16310, card: nvidia("NVIDIA GeForce RTX 3060", 12288, "566.36"), laptop: false, width: 1920, height: 1080 }
    }
    fn rtx4090() -> Machine {
        Machine { cpu: "13th Gen Intel(R) Core(TM) i9-13900K".into(), threads: 32, ram_mb: 65308, card: nvidia("NVIDIA GeForce RTX 4090", 24564, "621.24"), laptop: false, width: 3840, height: 2160 }
    }
    fn rx7800() -> Machine {
        let card = Card { vendor: "amd".into(), name: "AMD Radeon RX 7800 XT".into(), rtx_gen: None, driver: None, driver_text: "32.0.21013.1000".into(), vram_mb: 16368 };
        Machine { cpu: "AMD Ryzen 7 7700X 8-Core Processor".into(), threads: 16, ram_mb: 32480, card, laptop: false, width: 2560, height: 1440 }
    }
    fn get<'a>(p: &'a Plan, k: &str) -> &'a str {
        p.settings.iter().chain(p.launch.iter()).find(|(a, _)| a == k).map(|(_, v)| v.as_str()).unwrap_or("default")
    }

    #[test]
    fn every_profile_is_valid_on_every_machine() {
        for m in [reference(), rtx3060(), rtx4090(), rx7800()] {
            for p in plans(&m) {
                validate(&p, &m.card).unwrap_or_else(|e| panic!("{} on {}: {e}", p.id, m.card.name));
                // Experimental features only in the experimental profile.
                if p.id != "experimental" {
                    assert_eq!((get(&p, "frame_warp"), get(&p, "neural_rendering")), ("off", "off"), "{}", p.id);
                    assert_ne!(get(&p, "rainFix"), "on");
                }
            }
            assert_eq!(plans(&m).len(), PROFILES.len());
        }
    }

    #[test]
    fn reference_pc_rtx_5070_laptop_8gb() {
        let m = reference();
        let bal = plan("equilibrado", &m).unwrap();
        assert_eq!((get(&bal, "upscaler"), get(&bal, "upscaler_mode"), get(&bal, "frame_generator")), ("dlss", "quality", "dlss"));
        assert_eq!((get(&bal, "texture_detail"), bal.console), ("full", "s"));
        let perf = plan("rendimiento", &m).unwrap();
        assert_eq!((get(&perf, "texture_detail"), get(&perf, "draw_scale"), get(&perf, "upscaler_mode")), ("1 level down", "80%", "performance"));
        // 8 GB: no Series X and no longer reach even for quality.
        let q = plan("calidad", &m).unwrap();
        assert_eq!((q.console, get(&q, "draw_scale"), get(&q, "upscaler_mode")), ("s", "100%", "quality"));
        let lat = plan("latencia", &m).unwrap();
        assert_eq!((get(&lat, "frame_generation"), get(&lat, "reflex")), ("off", "boost"));
        // Experimental: Frame Warp with DLSS FG; Neural Rendering stays off on 8 GB.
        let x = plan("experimental", &m).unwrap();
        assert_eq!((get(&x, "frame_warp"), get(&x, "frame_generator"), get(&x, "neural_rendering")), ("on", "dlss", "off"));
        assert!(x.notes.contains(&"nr_vram".to_string()));
        assert_eq!(get(&x, "texture_detail"), "1 level down");
        assert!(bal.notes.contains(&"vram_8".to_string()) && bal.notes.contains(&"laptop".to_string()));
    }

    #[test]
    fn rtx_3060_12gb() {
        let m = rtx3060();
        let bal = plan("equilibrado", &m).unwrap();
        // No DLSS frame generation on an RTX 30: FSR's.
        assert_eq!((get(&bal, "upscaler"), get(&bal, "frame_generator")), ("dlss", "fsr"));
        let x = plan("experimental", &m).unwrap();
        // Frame Warp does not run with FSR's generation: generation off. Old driver: no NR.
        assert_eq!((get(&x, "frame_warp"), get(&x, "frame_generation"), get(&x, "neural_rendering")), ("on", "off", "off"));
        assert!(x.notes.contains(&"nr_driver".to_string()));
        let q = plan("calidad", &m).unwrap();
        assert_eq!((q.console, get(&q, "upscaler_mode")), ("x", "quality"));
    }

    #[test]
    fn rtx_4090_at_4k() {
        let m = rtx4090();
        let q = plan("calidad", &m).unwrap();
        assert_eq!((q.console, get(&q, "draw_scale"), get(&q, "upscaler_mode")), ("x", "125%", "quality"));
        let perf = plan("rendimiento", &m).unwrap();
        assert_eq!(get(&perf, "upscaler_mode"), "ultra performance");
        let x = plan("experimental", &m).unwrap();
        assert_eq!((get(&x, "frame_warp"), get(&x, "neural_rendering"), get(&x, "neural_rendering_scale")), ("on", "on", "25%"));
        assert_eq!(get(&x, "frame_generator"), "dlss");
        let mut at1440 = m.clone();
        (at1440.width, at1440.height) = (2560, 1440);
        assert_eq!(get(&plan("calidad", &at1440).unwrap(), "upscaler_mode"), "native");
    }

    #[test]
    fn amd_rx_7800_xt() {
        let m = rx7800();
        for p in plans(&m) {
            assert_eq!(get(&p, "upscaler"), "fsr", "{}", p.id);
            assert_ne!(get(&p, "frame_generator"), "dlss");
            assert_eq!(get(&p, "reflex"), "default", "Reflex is NVIDIA's");
            assert_eq!(get(&p, "frame_warp"), "off");
        }
        let q = plan("calidad", &m).unwrap();
        assert_eq!((q.console, get(&q, "upscaler_mode"), get(&q, "texture_detail")), ("x", "native", "full"));
    }

    #[test]
    fn small_cards_follow_vodkas_advice() {
        let mut m = reference();
        m.card = nvidia("NVIDIA GeForce RTX 3050", 6144, "621.24");
        for p in plans(&m) {
            assert_eq!(get(&p, "texture_detail"), "2 levels down");
            // PS5 Pro is Series X by definition, with its warning.
            if p.id == "ps5pro" {
                assert!(p.notes.contains(&"ps5pro_vram".to_string()));
                continue;
            }
            assert_eq!(p.console, "s");
        }
    }

    #[test]
    fn diff_lists_only_what_changes() {
        let m = reference();
        let p = plan("equilibrado", &m).unwrap();
        let mut ini: HashMap<String, String> = p.settings.iter().cloned().collect();
        ini.insert("upscaler_mode".into(), "performance".into());
        let launch: HashMap<String, String> = HashMap::new();
        let d = diff(&p, &ini, &launch, "x");
        assert_eq!(d.len(), 2);
        assert!(d.contains(&Change { key: "upscaler_mode".into(), store: Store::Ini, from: "performance".into(), to: "quality".into() }));
        assert!(d.iter().any(|c| c.key == "console" && c.to == "s"));
    }

    #[test]
    fn max_fps_and_ps5_pro_follow_vodka_0_8() {
        let m = reference();
        let f = plan("maxfps", &m).unwrap();
        assert_eq!((get(&f, "upscaler_mode"), get(&f, "draw_scale"), get(&f, "crowd_density"), get(&f, "texture_detail")), ("performance", "50%", "40%", "1 level down"));
        let pro = plan("ps5pro", &m).unwrap();
        assert_eq!((pro.console, get(&pro, "ray_reconstruction"), get(&pro, "reflex")), ("x", "on", "boost"));
        assert_eq!(pro.untested.len(), PS5_PRO_DETAIL.len());
        // 8 GB: below what VODKA asks for PS5 Pro.
        assert!(pro.notes.contains(&"ps5pro_vram".to_string()));
        assert!(!plan("ps5pro", &rtx4090()).unwrap().notes.contains(&"ps5pro_vram".to_string()));
        // On AMD neither Ray Reconstruction nor Reflex.
        let amd = plan("ps5pro", &rx7800()).unwrap();
        assert_eq!((get(&amd, "ray_reconstruction"), get(&amd, "reflex")), ("default", "default"));
        // Only the keys settings.ini has are written or listed.
        let mut ini: HashMap<String, String> = HashMap::new();
        ini.insert("bvh_quality".into(), "high".into());
        ini.insert("map_msaa".into(), "on".into());
        assert_eq!(untested_present(&pro, &ini).len(), 2);
        let d = diff(&pro, &ini, &HashMap::new(), "x");
        assert!(d.iter().any(|c| c.key == "bvh_quality" && c.to == "ultra"));
        assert!(!d.iter().any(|c| c.key == "map_msaa" || c.key == "vrs_enabled"));
    }

    #[test]
    fn names_to_generations() {
        assert_eq!(rtx_generation("NVIDIA GeForce RTX 5070 Laptop GPU"), Some(50));
        assert_eq!(rtx_generation("NVIDIA GeForce RTX 2060 SUPER"), Some(20));
        assert_eq!(rtx_generation("NVIDIA GeForce GTX 1660"), None);
        assert_eq!(vendor_of("AMD Radeon RX 7800 XT"), "amd");
        assert_eq!(vendor_of("Intel(R) Arc(TM) A770 Graphics"), "intel");
    }
}
