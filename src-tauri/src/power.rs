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

// ---------------------------------------------------------------------------------------------
// Limited power: Windows' battery saver and power mode, the plan's CPU limits, the card's power
// limit. Read only: Ocaso never changes any of them; the banner opens Windows' own settings.
// ---------------------------------------------------------------------------------------------

/// What holds the machine back, as Windows and the NVIDIA driver say.
#[derive(Serialize, Clone, Default, Debug)]
pub struct Limits {
    pub battery: bool,
    pub on_battery: bool,
    /// Windows' battery saver is on (SYSTEM_POWER_STATUS.SystemStatusFlag bit 0).
    pub battery_saver: bool,
    /// The power mode slider: "max_eficiencia", "max_rendimiento" or "" (balanced, or unknown),
    /// from the overlay scheme of the current power source.
    pub overlay: String,
    /// Windows' effective power mode (PowerRegisterForEffectivePowerModeNotifications): 0 battery
    /// saver, 1 better battery, 2 balanced, 3 high performance, 4 max performance, 5 game mode,
    /// 6 mixed reality.
    pub effective_mode: Option<i32>,
    /// The active plan's "maximum processor state" (PROCTHROTTLEMAX), in %, for the current source.
    pub cpu_max_pct: Option<u32>,
    /// The active plan's processor boost mode (PERFBOOSTMODE): 0 is off.
    pub cpu_boost: Option<u32>,
    pub gpu: Option<GpuPower>,
    /// A laptop with two graphics: the NVIDIA card drives no screen (it renders through the
    /// integrated one). Information, not a limit.
    pub hybrid: bool,
    /// What the banner says, worst first.
    pub findings: Vec<PowerFinding>,
    /// Something here costs frame rate ("warn" findings).
    pub limited: bool,
}

#[derive(Serialize, Clone, Default, Debug, PartialEq)]
pub struct GpuPower {
    pub name: String,
    /// The limit the driver enforces now, and the most the card may be given (W).
    pub enforced_w: f64,
    pub max_w: f64,
    pub default_w: Option<f64>,
    pub draw_w: Option<f64>,
    /// nvmlDeviceGetCurrentClocksEventReasons: why the clocks are held back right now.
    pub reasons: Vec<String>,
}

#[derive(Serialize, Clone, Default, Debug, PartialEq)]
pub struct PowerFinding {
    /// "warn" (costs frame rate) or "info".
    pub level: &'static str,
    pub code: &'static str,
    /// Spanish (English in src/i18n/en/vodka-graphics.ts).
    pub text: String,
}

/// Below this share of its maximum, the card's power limit is reported (a laptop in a power-saving
/// mode can give a 100 W card 12 W, and 10 fps).
pub const GPU_LIMIT_SHARE: f64 = 0.6;

const OVERLAY_BEST_EFFICIENCY: &str = "961cc777-2547-4f9d-8174-7d86181b8a7a";
const OVERLAY_BEST_PERFORMANCE: &str = "ded574b5-45a0-4f42-8737-46345c09c238";

/// The findings for these readings: pure, so it can be tested.
pub fn findings(l: &Limits) -> Vec<PowerFinding> {
    let mut v = vec![];
    let f = |level, code, text: String| PowerFinding { level, code, text };
    let saving = l.battery_saver || l.overlay == "max_eficiencia" || matches!(l.effective_mode, Some(0 | 1));
    if let Some(g) = &l.gpu {
        if g.max_w > 0.0 && g.enforced_w > 0.0 && g.enforced_w < g.max_w * GPU_LIMIT_SHARE {
            let text = if saving {
                format!("Tu portátil está en ahorro: la gráfica tiene {:.0} W de {:.0}.", g.enforced_w, g.max_w)
            } else {
                format!("La gráfica tiene {:.0} W de {:.0}.", g.enforced_w, g.max_w)
            };
            v.push(f("warn", "gpu_power", text));
        }
        if g.reasons.iter().any(|r| r == "hw_slowdown" || r == "power_brake") {
            v.push(f("warn", "gpu_brake", "La gráfica está frenada por hardware (alimentación o temperatura): revisa el cargador y la ventilación.".into()));
        }
    }
    if l.battery_saver {
        v.push(f("warn", "battery_saver", "El ahorro de batería de Windows está activado: baja la velocidad del procesador y de la gráfica.".into()));
    }
    // The power mode, with the card's watts when they are held under its maximum (and not
    // already said by "gpu_power").
    let watts = l.gpu.as_ref().filter(|g| g.max_w > 0.0 && g.enforced_w > 0.0 && g.enforced_w < g.max_w && g.enforced_w >= g.max_w * GPU_LIMIT_SHARE);
    let mode = if l.overlay == "max_eficiencia" {
        Some("el modo de energía de Windows está en «máxima eficiencia»")
    } else if !l.battery_saver && matches!(l.effective_mode, Some(0 | 1)) {
        Some("Windows está dando prioridad a la batería sobre el rendimiento")
    } else {
        None
    };
    if let Some(mode) = mode {
        let text = match watts {
            Some(g) => format!("Tu portátil está en ahorro: la gráfica tiene {:.0} W de {:.0} ({mode}).", g.enforced_w, g.max_w),
            None => format!("{}{}.", mode[..1].to_uppercase(), &mode[1..]),
        };
        v.push(f("warn", "power_mode", text));
    }
    if let Some(p) = l.cpu_max_pct.filter(|p| *p < 100) {
        v.push(f("warn", "cpu_max", format!("El plan de energía limita el procesador al {p} %.")));
    }
    if l.cpu_boost == Some(0) {
        v.push(f("warn", "cpu_boost", "El plan de energía tiene apagado el turbo del procesador.".into()));
    }
    if l.hybrid {
        v.push(f("info", "hybrid", "Gráfica híbrida: la NVIDIA dibuja a través de la integrada. Si tu portátil tiene modo «solo dGPU» o MUX, el juego puede ir algo mejor con él.".into()));
    }
    v
}

/// Reads everything (about 100 ms: NVML and DXGI are loaded and let go).
pub fn limits() -> Limits {
    let (battery, on_battery, _) = battery();
    let mut l = Limits { battery, on_battery, battery_saver: win::battery_saver(), ..Default::default() };
    l.overlay = match win::overlay(on_battery).as_deref() {
        Some(OVERLAY_BEST_EFFICIENCY) => "max_eficiencia".into(),
        Some(OVERLAY_BEST_PERFORMANCE) => "max_rendimiento".into(),
        _ => String::new(),
    };
    l.effective_mode = win::effective_mode();
    // Processor power management: PROCTHROTTLEMAX and PERFBOOSTMODE of the active plan.
    const SUB_PROCESSOR: u128 = 0x54533251_82be_4824_96c1_47b60b740d00;
    const PROCTHROTTLEMAX: u128 = 0xbc5038f7_23e0_4960_96da_33abaf5935ec;
    const PERFBOOSTMODE: u128 = 0xbe337238_0d82_4146_a960_4f3749d470c7;
    l.cpu_max_pct = win::plan_value(SUB_PROCESSOR, PROCTHROTTLEMAX, on_battery);
    l.cpu_boost = win::plan_value(SUB_PROCESSOR, PERFBOOSTMODE, on_battery);
    l.gpu = win::nvidia_power();
    l.hybrid = l.gpu.is_some() && win::nvidia_without_outputs();
    l.findings = findings(&l);
    l.limited = l.findings.iter().any(|f| f.level == "warn");
    l
}

/// The warnings alone, for the check before playing (vodka_update::preflight).
pub fn limit_warnings() -> Vec<PowerFinding> {
    limits().findings.into_iter().filter(|f| f.level == "warn").collect()
}

/// A display as DXGI describes it, for the HDR proposal.
#[derive(Serialize, Clone, Default, Debug, PartialEq)]
pub struct Display {
    pub name: String,
    pub adapter: String,
    pub width: i32,
    pub height: i32,
    /// Windows has HDR on for it (colour space G2084/P2020).
    pub hdr: bool,
    pub bits: u32,
    pub min_nits: f32,
    pub max_nits: f32,
    pub full_frame_nits: f32,
}

pub fn displays() -> Vec<Display> {
    win::displays()
}

/// The HDR values VODKA 0.7.6+ takes, for a display: its peak brightness as the nearest of VODKA's
/// steps (settings.rs:430-434 at v0.8.1), VODKA's neutral black level (its default, 50) and
/// 203 nits for the HUD (the reference white of ITU-R BT.2408). None when Windows does not report
/// HDR on for it.
pub const HDR_MIN_NITS: f32 = 350.0;

pub fn hdr_suggestion(d: &Display) -> Option<Vec<(String, String)>> {
    // Below HDR400 the panel reports HDR but has no room for it (a laptop panel of 120 nits
    // with Windows' HDR on): nothing to propose.
    if !d.hdr || d.max_nits < HDR_MIN_NITS {
        return None;
    }
    const PEAKS: [u32; 20] = [400, 500, 600, 700, 800, 900, 1000, 1100, 1200, 1300, 1400, 1500, 1600, 1700, 1800, 1900, 2000, 2500, 3000, 4000];
    let peak = PEAKS.iter().min_by_key(|p| ((**p as f32) - d.max_nits).abs() as u32).unwrap();
    Some(vec![
        ("hdr".into(), "on".into()),
        ("hdr_peak_brightness".into(), peak.to_string()),
        ("hdr_black_level".into(), "50".into()),
        ("hdr_paper_white".into(), "203".into()),
    ])
}

#[cfg(windows)]
mod win {
    use super::{Display, GpuPower};
    use std::ffi::c_void;
    use windows_sys::core::GUID;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
        fn FreeLibrary(module: *mut c_void) -> i32;
        fn LocalFree(mem: *mut c_void) -> *mut c_void;
    }
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(key: *mut c_void, sub: *const u16, value: *const u16, flags: u32, ty: *mut u32, data: *mut c_void, len: *mut u32) -> u32;
    }
    const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x800;
    const RRF_RT_REG_SZ: u32 = 0x2;

    fn hklm() -> *mut c_void {
        // HKEY_LOCAL_MACHINE, sign-extended as winreg.h defines it.
        0x8000_0002u32 as i32 as isize as *mut c_void
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    /// A DLL loaded for one reading and let go after.
    struct Lib(*mut c_void);
    impl Lib {
        fn system(name: &str) -> Option<Lib> {
            let w = wide(name);
            // SAFETY: a NUL-terminated name; only System32 is searched.
            let h = unsafe { LoadLibraryExW(w.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
            (!h.is_null()).then_some(Lib(h))
        }
        fn at(path: &str) -> Option<Lib> {
            let w = wide(path);
            // SAFETY: a full path, so no search order is involved.
            let h = unsafe { LoadLibraryExW(w.as_ptr(), std::ptr::null_mut(), 0) };
            (!h.is_null()).then_some(Lib(h))
        }
        /// SAFETY: the caller states the function's real signature as `T` (a fn pointer type).
        unsafe fn get<T: Copy>(&self, name: &[u8]) -> Option<T> {
            debug_assert!(name.ends_with(&[0]));
            let p = unsafe { GetProcAddress(self.0, name.as_ptr()) };
            (!p.is_null()).then(|| unsafe { std::mem::transmute_copy::<*mut c_void, T>(&p) })
        }
    }
    impl Drop for Lib {
        fn drop(&mut self) {
            // SAFETY: loaded by Lib and not used after.
            unsafe { FreeLibrary(self.0) };
        }
    }

    pub fn battery_saver() -> bool {
        use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
        let mut s: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
        // SAFETY: a zeroed struct of the right type.
        (unsafe { GetSystemPowerStatus(&mut s) } != 0) && s.SystemStatusFlag & 1 == 1
    }

    /// The overlay scheme of the power mode slider for the current source (a GUID), from
    /// HKLM\SYSTEM\CurrentControlSet\Control\Power\User\PowerSchemes.
    pub fn overlay(on_battery: bool) -> Option<String> {
        let sub = wide(r"SYSTEM\CurrentControlSet\Control\Power\User\PowerSchemes");
        let name = wide(if on_battery { "ActiveOverlayDcPowerScheme" } else { "ActiveOverlayAcPowerScheme" });
        let mut buf = [0u16; 64];
        let mut len = (buf.len() * 2) as u32;
        // SAFETY: a buffer of `len` bytes; REG_SZ only.
        let r = unsafe { RegGetValueW(hklm(), sub.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut len) };
        if r != 0 {
            return None;
        }
        let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..n]).trim().to_ascii_lowercase())
    }

    static MODE: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);
    unsafe extern "system" fn on_mode(mode: i32, _ctx: *const c_void) {
        MODE.store(mode, std::sync::atomic::Ordering::SeqCst);
    }

    /// Windows calls back at once with the current mode; Ocaso unregisters right after.
    pub fn effective_mode() -> Option<i32> {
        type Register = unsafe extern "system" fn(u32, unsafe extern "system" fn(i32, *const c_void), *const c_void, *mut *mut c_void) -> i32;
        type Unregister = unsafe extern "system" fn(*const c_void) -> i32;
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _one = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let lib = Lib::system("powrprof.dll")?;
        // SAFETY: the signatures of powerbase.h (EFFECTIVE_POWER_MODE_V2 = 2).
        let (reg, unreg) = unsafe { (lib.get::<Register>(b"PowerRegisterForEffectivePowerModeNotifications\0")?, lib.get::<Unregister>(b"PowerUnregisterFromEffectivePowerModeNotifications\0")?) };
        MODE.store(-1, std::sync::atomic::Ordering::SeqCst);
        let mut handle: *mut c_void = std::ptr::null_mut();
        // SAFETY: a static callback; the handle is unregistered below.
        if unsafe { reg(2, on_mode, std::ptr::null(), &mut handle) } < 0 {
            return None;
        }
        let until = std::time::Instant::now() + std::time::Duration::from_millis(500);
        while MODE.load(std::sync::atomic::Ordering::SeqCst) < 0 && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        // SAFETY: the handle registration gave.
        unsafe { unreg(handle) };
        let m = MODE.load(std::sync::atomic::Ordering::SeqCst);
        (m >= 0).then_some(m)
    }

    /// A setting of the active power plan, for the current source.
    pub fn plan_value(sub: u128, setting: u128, on_battery: bool) -> Option<u32> {
        type Active = unsafe extern "system" fn(*mut c_void, *mut *mut GUID) -> u32;
        type Read = unsafe extern "system" fn(*mut c_void, *const GUID, *const GUID, *const GUID, *mut u32) -> u32;
        let lib = Lib::system("powrprof.dll")?;
        // SAFETY: powersetting.h's signatures.
        let (active, read) = unsafe { (lib.get::<Active>(b"PowerGetActiveScheme\0")?, lib.get::<Read>(if on_battery { b"PowerReadDCValueIndex\0" } else { b"PowerReadACValueIndex\0" })?) };
        let mut scheme: *mut GUID = std::ptr::null_mut();
        // SAFETY: Windows allocates the GUID; LocalFree releases it.
        if unsafe { active(std::ptr::null_mut(), &mut scheme) } != 0 || scheme.is_null() {
            return None;
        }
        let (sub, setting) = (GUID::from_u128(sub), GUID::from_u128(setting));
        let mut v = 0u32;
        // SAFETY: valid GUID pointers and an out value.
        let r = unsafe { read(std::ptr::null_mut(), scheme, &sub, &setting, &mut v) };
        unsafe { LocalFree(scheme.cast()) };
        (r == 0).then_some(v)
    }

    /// The NVIDIA card's power limits through NVML (nvml.dll, installed with the driver), loaded
    /// only for this reading. None without an NVIDIA card or driver.
    pub fn nvidia_power() -> Option<GpuPower> {
        let sys = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let lib = Lib::at(&format!(r"{sys}\System32\nvml.dll")).or_else(|| {
            let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
            Lib::at(&format!(r"{pf}\NVIDIA Corporation\NVSMI\nvml.dll"))
        })?;
        type Init = unsafe extern "C" fn() -> i32;
        type Count = unsafe extern "C" fn(*mut u32) -> i32;
        type Handle = unsafe extern "C" fn(u32, *mut *mut c_void) -> i32;
        type Name = unsafe extern "C" fn(*mut c_void, *mut u8, u32) -> i32;
        type Mw = unsafe extern "C" fn(*mut c_void, *mut u32) -> i32;
        type Range = unsafe extern "C" fn(*mut c_void, *mut u32, *mut u32) -> i32;
        type Reasons = unsafe extern "C" fn(*mut c_void, *mut u64) -> i32;
        // SAFETY: the signatures of nvml.h; NVML is shut down before the DLL is let go.
        unsafe {
            let init = lib.get::<Init>(b"nvmlInit_v2\0")?;
            let shutdown = lib.get::<Init>(b"nvmlShutdown\0")?;
            if init() != 0 {
                return None;
            }
            let read = || -> Option<GpuPower> {
                let mut n = 0u32;
                if lib.get::<Count>(b"nvmlDeviceGetCount_v2\0")?(&mut n) != 0 || n == 0 {
                    return None;
                }
                let get = lib.get::<Handle>(b"nvmlDeviceGetHandleByIndex_v2\0")?;
                let enforced = lib.get::<Mw>(b"nvmlDeviceGetEnforcedPowerLimit\0")?;
                let range = lib.get::<Range>(b"nvmlDeviceGetPowerManagementLimitConstraints\0")?;
                let name_fn = lib.get::<Name>(b"nvmlDeviceGetName\0");
                let default_fn = lib.get::<Mw>(b"nvmlDeviceGetPowerManagementDefaultLimit\0");
                let usage_fn = lib.get::<Mw>(b"nvmlDeviceGetPowerUsage\0");
                let reasons_fn = lib.get::<Reasons>(b"nvmlDeviceGetCurrentClocksEventReasons\0").or_else(|| lib.get::<Reasons>(b"nvmlDeviceGetCurrentClocksThrottleReasons\0"));
                let watts = |f: Option<Mw>, h: *mut c_void| -> Option<f64> {
                    let mut v = 0u32;
                    (f?(h, &mut v) == 0 && v > 0).then_some(v as f64 / 1000.0)
                };
                // The card with the highest maximum (a desktop with two cards: the main one).
                let mut best: Option<GpuPower> = None;
                for i in 0..n.min(8) {
                    let mut h = std::ptr::null_mut();
                    if get(i, &mut h) != 0 {
                        continue;
                    }
                    let (mut e, mut lo, mut hi) = (0u32, 0u32, 0u32);
                    if enforced(h, &mut e) != 0 || range(h, &mut lo, &mut hi) != 0 || hi == 0 {
                        continue;
                    }
                    let mut buf = [0u8; 96];
                    let name = match name_fn {
                        Some(f) if f(h, buf.as_mut_ptr(), buf.len() as u32) == 0 => String::from_utf8_lossy(&buf[..buf.iter().position(|b| *b == 0).unwrap_or(0)]).into_owned(),
                        _ => String::new(),
                    };
                    let mut bits = 0u64;
                    let reasons = match reasons_fn {
                        Some(f) if f(h, &mut bits) == 0 => super::clock_reasons(bits),
                        _ => vec![],
                    };
                    let g = GpuPower { name, enforced_w: e as f64 / 1000.0, max_w: hi as f64 / 1000.0, default_w: watts(default_fn, h), draw_w: watts(usage_fn, h), reasons };
                    if best.as_ref().is_none_or(|b| g.max_w > b.max_w) {
                        best = Some(g);
                    }
                }
                best
            };
            let out = read();
            shutdown();
            out
        }
    }

    #[repr(C)]
    struct AdapterDesc1 {
        description: [u16; 128],
        vendor_id: u32,
        device_id: u32,
        sub_sys_id: u32,
        revision: u32,
        dedicated_video_memory: usize,
        dedicated_system_memory: usize,
        shared_system_memory: usize,
        luid_low: u32,
        luid_high: i32,
        flags: u32,
    }

    #[repr(C)]
    struct OutputDesc1 {
        device_name: [u16; 32],
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        attached: i32,
        rotation: u32,
        monitor: *mut c_void,
        bits_per_color: u32,
        color_space: u32,
        primaries: [f32; 8],
        min_luminance: f32,
        max_luminance: f32,
        max_full_frame_luminance: f32,
    }

    /// A COM pointer released when dropped; calls go through its vtable by index.
    struct Com(*mut c_void);
    impl Com {
        /// SAFETY: `i` is the method's index in the interface's vtable and `T` its signature.
        unsafe fn method<T: Copy>(&self, i: usize) -> T {
            unsafe {
                let vtbl = *(self.0 as *const *const *mut c_void);
                std::mem::transmute_copy::<*mut c_void, T>(&*vtbl.add(i))
            }
        }
    }
    impl Drop for Com {
        fn drop(&mut self) {
            // SAFETY: IUnknown::Release, index 2.
            unsafe {
                let release: unsafe extern "system" fn(*mut c_void) -> u32 = self.method(2);
                release(self.0);
            }
        }
    }

    /// Each adapter (name, vendor) with its outputs, through DXGI 1.6 where Windows has it.
    fn adapters() -> Option<Vec<(String, u32, Vec<Display>)>> {
        type Create = unsafe extern "system" fn(*const GUID, *mut *mut c_void) -> i32;
        let lib = Lib::system("dxgi.dll")?;
        // SAFETY: dxgi.h's signature.
        let create = unsafe { lib.get::<Create>(b"CreateDXGIFactory1\0")? };
        const IID_FACTORY1: u128 = 0x770aae78_f26f_4dba_a829_253c83d1b387;
        const IID_OUTPUT6: u128 = 0x068346e8_aaec_4b84_add7_137f513f77a1;
        let mut f = std::ptr::null_mut();
        // SAFETY: COM out-pointer.
        if unsafe { create(&GUID::from_u128(IID_FACTORY1), &mut f) } < 0 || f.is_null() {
            return None;
        }
        let factory = Com(f);
        let mut out = vec![];
        type EnumAdapters1 = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32;
        type GetDesc1 = unsafe extern "system" fn(*mut c_void, *mut AdapterDesc1) -> i32;
        type EnumOutputs = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32;
        type Query = unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32;
        type OutDesc1 = unsafe extern "system" fn(*mut c_void, *mut OutputDesc1) -> i32;
        // SAFETY: vtable indices of dxgi.h / dxgi1_6.h: IDXGIFactory1::EnumAdapters1 12,
        // IDXGIAdapter::EnumOutputs 7, IDXGIAdapter1::GetDesc1 10, IUnknown::QueryInterface 0,
        // IDXGIOutput6::GetDesc1 27. Every pointer is released by Com.
        unsafe {
            let enum_adapters: EnumAdapters1 = factory.method(12);
            for i in 0..16 {
                let mut a = std::ptr::null_mut();
                if enum_adapters(factory.0, i, &mut a) < 0 || a.is_null() {
                    break;
                }
                let adapter = Com(a);
                let mut desc: AdapterDesc1 = std::mem::zeroed();
                let get_desc: GetDesc1 = adapter.method(10);
                if get_desc(adapter.0, &mut desc) < 0 {
                    continue;
                }
                let n = desc.description.iter().position(|c| *c == 0).unwrap_or(128);
                let name = String::from_utf16_lossy(&desc.description[..n]);
                let mut displays = vec![];
                let enum_outputs: EnumOutputs = adapter.method(7);
                for j in 0..16 {
                    let mut o = std::ptr::null_mut();
                    if enum_outputs(adapter.0, j, &mut o) < 0 || o.is_null() {
                        break;
                    }
                    let output = Com(o);
                    let query: Query = output.method(0);
                    let mut o6 = std::ptr::null_mut();
                    let mut d = Display { adapter: name.clone(), ..Default::default() };
                    if query(output.0, &GUID::from_u128(IID_OUTPUT6), &mut o6) >= 0 && !o6.is_null() {
                        let out6 = Com(o6);
                        let mut od: OutputDesc1 = std::mem::zeroed();
                        let get: OutDesc1 = out6.method(27);
                        if get(out6.0, &mut od) >= 0 {
                            let n = od.device_name.iter().position(|c| *c == 0).unwrap_or(32);
                            d.name = String::from_utf16_lossy(&od.device_name[..n]);
                            d.width = od.right - od.left;
                            d.height = od.bottom - od.top;
                            // DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020 = 12.
                            d.hdr = od.color_space == 12;
                            d.bits = od.bits_per_color;
                            d.min_nits = od.min_luminance;
                            d.max_nits = od.max_luminance;
                            d.full_frame_nits = od.max_full_frame_luminance;
                        }
                    }
                    displays.push(d);
                }
                out.push((name, desc.vendor_id, displays));
            }
        }
        Some(out)
    }

    pub fn displays() -> Vec<Display> {
        adapters().unwrap_or_default().into_iter().flat_map(|(_, _, d)| d).collect()
    }

    /// An NVIDIA adapter (vendor 0x10DE) with no outputs while another adapter has them.
    pub fn nvidia_without_outputs() -> bool {
        let Some(a) = adapters() else { return false };
        let nvidia_dark = a.iter().any(|(_, v, d)| *v == 0x10DE && d.is_empty());
        let other_lit = a.iter().any(|(_, v, d)| *v != 0x10DE && !d.is_empty());
        nvidia_dark && other_lit
    }
}

#[cfg(not(windows))]
mod win {
    use super::{Display, GpuPower};
    pub fn battery_saver() -> bool {
        false
    }
    pub fn overlay(_: bool) -> Option<String> {
        None
    }
    pub fn effective_mode() -> Option<i32> {
        None
    }
    pub fn plan_value(_: u128, _: u128, _: bool) -> Option<u32> {
        None
    }
    pub fn nvidia_power() -> Option<GpuPower> {
        None
    }
    pub fn displays() -> Vec<Display> {
        vec![]
    }
    pub fn nvidia_without_outputs() -> bool {
        false
    }
}

/// NVML's clocks event reasons (nvml.h nvmlClocksEventReason*), by name.
pub fn clock_reasons(bits: u64) -> Vec<String> {
    [(0x1, "idle"), (0x2, "app_clocks"), (0x4, "sw_power_cap"), (0x8, "hw_slowdown"), (0x10, "sync_boost"), (0x20, "sw_thermal"), (0x40, "hw_thermal"), (0x80, "power_brake"), (0x100, "display_clocks")]
        .iter()
        .filter(|(b, _)| bits & b != 0)
        .map(|(_, n)| n.to_string())
        .collect()
}

pub(crate) mod commands {
    use super::*;

    #[tauri::command]
    pub(crate) async fn power_limits() -> Res<Limits> {
        crate::blocking(|| Ok(limits())).await
    }

    /// Opens Windows' power settings (Ocaso changes nothing itself).
    #[tauri::command]
    pub(crate) fn open_power_settings() -> Res<()> {
        #[cfg(windows)]
        {
            use windows_sys::Win32::UI::Shell::ShellExecuteW;
            let w = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
            let (verb, uri) = (w("open"), w("ms-settings:powersleep"));
            // SAFETY: NUL-terminated strings; a URI Windows opens in Settings.
            let r = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), uri.as_ptr(), std::ptr::null(), std::ptr::null(), 1) } as isize;
            if r <= 32 {
                return Err("no se pudo abrir la configuración de energía de Windows".into());
            }
        }
        Ok(())
    }

    #[derive(Serialize)]
    pub struct HdrView {
        pub displays: Vec<Display>,
        /// The values for the first display with HDR on (empty when none).
        pub suggestion: Vec<(String, String)>,
        pub display: String,
    }

    /// What Windows says of the screens, and VODKA's HDR values for the one with HDR on.
    #[tauri::command]
    pub(crate) async fn vodka_hdr_suggest() -> Res<HdrView> {
        crate::blocking(|| {
            let displays = displays();
            let pick = displays.iter().find(|d| d.hdr);
            let suggestion = pick.and_then(hdr_suggestion).unwrap_or_default();
            Ok(HdrView { display: pick.map(|d| d.name.clone()).unwrap_or_default(), suggestion, displays })
        })
        .await
    }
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

    /// The real reading on this PC (prints it; never changes anything).
    #[test]
    fn reads_the_limits_of_this_pc() {
        let l = super::limits();
        println!("{}", serde_json::to_string_pretty(&l).unwrap());
        for d in super::displays() {
            println!("pantalla {d:?} -> {:?}", super::hdr_suggestion(&d));
        }
        assert_eq!(l.limited, l.findings.iter().any(|f| f.level == "warn"));
    }

    #[test]
    fn findings_for_a_laptop_in_saving_mode() {
        use super::*;
        let gpu = |e: f64, m: f64| Some(GpuPower { name: "RTX 5070 Laptop".into(), enforced_w: e, max_w: m, ..Default::default() });
        // The case that gave 10 fps: 12 W of 100 in «máxima eficiencia».
        let l = Limits { overlay: "max_eficiencia".into(), gpu: gpu(12.0, 100.0), ..Default::default() };
        let f = findings(&l);
        assert_eq!(f[0].code, "gpu_power");
        assert_eq!(f[0].text, "Tu portátil está en ahorro: la gráfica tiene 12 W de 100.");
        assert!(f.iter().any(|x| x.code == "power_mode"));
        // 68 of 100 is fine; 59 of 100 is not, and without a saving mode it says only the figures.
        assert!(findings(&Limits { gpu: gpu(68.0, 100.0), ..Default::default() }).is_empty());
        assert_eq!(findings(&Limits { gpu: gpu(59.0, 100.0), ..Default::default() })[0].text, "La gráfica tiene 59 W de 100.");
        let cpu = findings(&Limits { cpu_max_pct: Some(80), cpu_boost: Some(0), battery_saver: true, ..Default::default() });
        assert_eq!(cpu.iter().map(|f| f.code).collect::<Vec<_>>(), ["battery_saver", "cpu_max", "cpu_boost"]);
        assert!(findings(&Limits { cpu_max_pct: Some(100), cpu_boost: Some(2), effective_mode: Some(2), ..Default::default() }).is_empty());
        assert_eq!(findings(&Limits { effective_mode: Some(1), ..Default::default() })[0].text, "Windows está dando prioridad a la batería sobre el rendimiento.");
        // This PC: «máxima eficiencia» and 65 W of 100 (above the 60 %, so it goes in the mode's line).
        let here = findings(&Limits { overlay: "max_eficiencia".into(), effective_mode: Some(1), gpu: gpu(65.0, 100.0), ..Default::default() });
        assert_eq!(here.len(), 1);
        assert_eq!(here[0].text, "Tu portátil está en ahorro: la gráfica tiene 65 W de 100 (el modo de energía de Windows está en «máxima eficiencia»).");
        let hy = findings(&Limits { hybrid: true, ..Default::default() });
        assert_eq!((hy[0].level, hy[0].code), ("info", "hybrid"));
        assert_eq!(clock_reasons(0x1 | 0x8 | 0x80), ["idle", "hw_slowdown", "power_brake"]);
        assert!(findings(&Limits { gpu: Some(GpuPower { enforced_w: 90.0, max_w: 100.0, reasons: vec!["power_brake".into()], ..Default::default() }), ..Default::default() }).iter().any(|f| f.code == "gpu_brake"));
    }

    #[test]
    fn hdr_values_from_the_display() {
        use super::*;
        let d = |hdr: bool, max: f32| Display { hdr, max_nits: max, ..Default::default() };
        assert_eq!(hdr_suggestion(&d(false, 1000.0)), None);
        let s = hdr_suggestion(&d(true, 1015.0)).unwrap();
        assert!(s.contains(&("hdr_peak_brightness".to_string(), "1000".to_string())));
        assert!(s.contains(&("hdr_paper_white".to_string(), "203".to_string())));
        assert_eq!(hdr_suggestion(&d(true, 450.0)).unwrap()[1].1, "400");
        // A laptop panel of 123 nits with Windows' HDR on: nothing to propose.
        assert_eq!(hdr_suggestion(&d(true, 123.2)), None);
        assert_eq!(hdr_suggestion(&d(true, 2300.0)).unwrap()[1].1, "2500");
        assert_eq!(hdr_suggestion(&d(true, 9000.0)).unwrap()[1].1, "4000");
    }

}
