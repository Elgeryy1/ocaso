//! Laptop mode: on battery, the game starts with the "rendimiento" preset and Series S, and the
//! player's own values come back the next time it starts plugged in. While it runs, the GPU
//! temperature is watched and a warning goes out when it stays too high.
//! Reads only Windows' power status and nvidia-smi: nothing is installed, no driver is touched.

use crate::util::{Paths, Profile, Res};
use serde::Serialize;
use std::collections::HashMap;

/// The "rendimiento" preset of the settings page (src/labels.ts), the same values.
pub const PRESET: [(&str, &str); 7] = [
    ("upscaler", "dlss"),
    ("upscaler_mode", "performance"),
    ("frame_generation", "2x"),
    ("frame_generator", "dlss"),
    ("reflex", "on"),
    ("texture_detail", "1 level down"),
    ("motion_blur", "off"),
];

/// Above this the GPU is warned about (most laptop GPUs throttle at 87 to 93 °C).
pub const HOT_C: f64 = 87.0;

#[derive(Serialize, Clone, Default)]
pub struct PowerStatus {
    /// There is a battery at all.
    pub battery: bool,
    pub on_battery: bool,
    pub percent: Option<u8>,
    pub gpu_temp: Option<f64>,
    pub laptop_mode: bool,
    /// The player's own values are kept aside, waiting for the charger.
    pub saved: bool,
}

#[cfg(windows)]
pub fn battery() -> (bool, bool, Option<u8>) {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut s: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    if unsafe { GetSystemPowerStatus(&mut s) } == 0 {
        return (false, false, None);
    }
    // BatteryFlag 128 = no battery, 255 = unknown.
    let has = s.BatteryFlag != 128 && s.BatteryFlag != 255;
    (has, has && s.ACLineStatus == 0, (s.BatteryLifePercent <= 100).then_some(s.BatteryLifePercent))
}

#[cfg(not(windows))]
pub fn battery() -> (bool, bool, Option<u8>) {
    (false, false, None)
}

pub fn gpu_temp() -> Option<f64> {
    let mut c = std::process::Command::new("nvidia-smi.exe");
    c.args(["--query-gpu=temperature.gpu", "--format=csv,noheader,nounits"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let out = c.output().ok()?;
    String::from_utf8_lossy(&out.stdout).lines().next()?.trim().parse().ok()
}

pub fn status(cfg: &crate::util::LauncherConfig, with_temp: bool) -> PowerStatus {
    let (battery, on_battery, percent) = battery();
    PowerStatus { battery, on_battery, percent, gpu_temp: if with_temp { gpu_temp() } else { None }, laptop_mode: cfg.laptop_mode, saved: !cfg.laptop_saved.is_empty() }
}

/// Before a launch: on battery, put the preset in (keeping the player's values aside once);
/// plugged in, put the player's values back. Returns what it did, for the player, and whether
/// the launch should use Series S.
pub fn before_launch(paths: &Paths, profile: Profile, cfg: &mut crate::util::LauncherConfig) -> Res<(Option<String>, bool)> {
    if !cfg.laptop_mode {
        return Ok((None, false));
    }
    let key = profile.key().to_string();
    let (_, on_battery, percent) = battery();
    let opts = crate::ini::read_settings(paths, profile)?;
    if on_battery {
        let mut saved: HashMap<String, String> = cfg.laptop_saved.get(&key).cloned().unwrap_or_default();
        let mut changes = HashMap::new();
        for (k, v) in PRESET {
            let Some(o) = opts.iter().find(|o| o.key == k) else { continue };
            if !o.values.is_empty() && !o.values.iter().any(|x| x == v) {
                continue;
            }
            saved.entry(k.to_string()).or_insert_with(|| o.value.clone());
            changes.insert(k.to_string(), v.to_string());
        }
        crate::ini::write_settings(paths, profile, changes)?;
        cfg.laptop_saved.insert(key, saved);
        let pct = percent.map(|p| format!(" ({p} %)")).unwrap_or_default();
        return Ok((Some(format!("Vas con batería{pct}: juegas con el perfil rendimiento y en Series S. Al enchufar el cargador, la próxima vez vuelve tu configuración.")), true));
    }
    if let Some(saved) = cfg.laptop_saved.remove(&key) {
        let changes: HashMap<String, String> = saved.into_iter().filter(|(k, _)| opts.iter().any(|o| &o.key == k)).collect();
        crate::ini::write_settings(paths, profile, changes)?;
        return Ok((Some("Con el cargador puesto: vuelve tu configuración de gráficos.".into()), false));
    }
    Ok((None, false))
}

/// How often the GPU is read while playing: every read starts nvidia-smi (a new process that
/// starts NVML, 0.1-0.3 s), which can show as a hitch in the game. Laptops, where the warning
/// matters, more often.
pub fn watch_every(laptop_mode: bool) -> std::time::Duration {
    std::time::Duration::from_secs(if laptop_mode { 30 } else { 60 })
}

/// Watches the GPU while `running` says the game is on, reading it `every` so often. Calls `hot`
/// once each time the temperature stays at or above HOT_C for two reads in a row, and returns
/// the highest seen, within a second of `running` turning false.
pub fn watch(running: impl Fn() -> bool, every: std::time::Duration, hot: impl Fn(f64)) -> Option<f64> {
    let mut max: Option<f64> = None;
    let mut streak = 0;
    let mut warned = false;
    while running() {
        if let Some(t) = gpu_temp() {
            max = Some(max.map_or(t, |m: f64| m.max(t)));
            if t >= HOT_C {
                streak += 1;
                if streak >= 2 && !warned {
                    hot(t);
                    warned = true;
                }
            } else {
                streak = 0;
                if t < HOT_C - 7.0 {
                    warned = false;
                }
            }
        } else if max.is_none() {
            return None; // no NVIDIA GPU to read
        }
        let until = std::time::Instant::now() + every;
        while running() && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_secs(1).min(every));
        }
    }
    max
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "reads the real settings under OCASO_ROOT, read-only"]
    fn preset_fits_real_settings() {
        let p = crate::util::Paths::new(&std::env::var("OCASO_ROOT").unwrap()).unwrap();
        let opts = crate::ini::read_settings(&p, crate::util::Profile::Main).unwrap();
        for (k, v) in super::PRESET {
            let o = opts.iter().find(|o| o.key == k).unwrap_or_else(|| panic!("falta {k}"));
            assert!(o.values.is_empty() || o.values.iter().any(|x| x == v), "{k}={v} no vale: {:?}", o.values);
            println!("{k}: ahora {} -> {v}", o.value);
        }
    }

    #[test]
    fn reads_this_pc() {
        let (has, on, pct) = super::battery();
        println!("bateria={has} con_bateria={on} porcentaje={pct:?} gpu={:?}", super::gpu_temp());
    }
}
