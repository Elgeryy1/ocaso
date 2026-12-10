//! Benchmark of a stretch of play: frame times (PresentMon when Windows lets it trace, else
//! larp's own log), RAM, VRAM, GPU load and temperatures, saved so a normal session can be
//! compared with a Console Mode one. Reads only: no drivers, nothing installed.

use crate::util::{err, Paths, Res};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct BenchResult {
    pub file: String,
    pub label: String,
    pub mode: String, // "consola" or "normal"
    pub created: String,
    pub seconds: u32,
    /// "PresentMon" or "log de larp".
    pub frames_source: String,
    pub frames_note: String,
    pub frames: u64,
    pub avg_fps: Option<f64>,
    pub low1_fps: Option<f64>,
    pub low01_fps: Option<f64>,
    pub ft_p50: Option<f64>,
    pub ft_p95: Option<f64>,
    pub ft_p99: Option<f64>,
    pub ft_max: Option<f64>,
    pub ram_used_avg_mb: Option<f64>,
    pub ram_used_max_mb: Option<f64>,
    pub game_ram_max_mb: Option<f64>,
    pub vram_avg_mb: Option<f64>,
    pub vram_max_mb: Option<f64>,
    pub gpu_util_avg: Option<f64>,
    pub gpu_temp_avg: Option<f64>,
    pub gpu_temp_max: Option<f64>,
    pub gpu_power_avg: Option<f64>,
    pub cpu_temp_avg: Option<f64>,
    pub cpu_temp_max: Option<f64>,
    pub console: String,
    pub profile: String,
    /// Which port was measured ("LarpCity 1.3", "Darner"…); empty in results from before 2.1.
    pub port: String,
}

#[derive(Serialize, Clone, Default)]
pub struct BenchStatus {
    pub running: bool,
    pub elapsed: u32,
    pub total: u32,
    pub label: String,
    pub last: Option<BenchResult>,
    pub error: Option<String>,
}

pub type Shared = Arc<Mutex<BenchStatus>>;

fn dir(app_dir: &Path) -> PathBuf {
    app_dir.join("benchmarks")
}

pub fn list(app_dir: &Path) -> Vec<BenchResult> {
    let mut v: Vec<BenchResult> = fs::read_dir(dir(app_dir))
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().extension().map(|x| x == "json").unwrap_or(false))
                .filter_map(|e| fs::read_to_string(e.path()).ok().and_then(|s| serde_json::from_str(&s).ok()))
                .collect()
        })
        .unwrap_or_default();
    v.sort_by(|a, b| b.file.cmp(&a.file));
    v
}

pub fn delete(app_dir: &Path, file: &str) -> Res<()> {
    if file.contains(['/', '\\']) || file.contains("..") || !file.ends_with(".json") {
        return Err("benchmark no válido".into());
    }
    fs::remove_file(dir(app_dir).join(file)).map_err(err("borrar el benchmark"))
}

// ---------- statistics ----------

fn mean(v: &[f64]) -> Option<f64> {
    if v.is_empty() { None } else { Some(v.iter().sum::<f64>() / v.len() as f64) }
}

fn max(v: &[f64]) -> Option<f64> {
    v.iter().cloned().fold(None, |m, x| Some(m.map_or(x, |m: f64| m.max(x))))
}

/// Nearest-rank percentile of an ascending slice.
fn pct(sorted: &[f64], p: f64) -> Option<f64> {
    if sorted.is_empty() {
        return None;
    }
    let i = ((p / 100.0) * sorted.len() as f64).ceil() as usize;
    Some(sorted[i.clamp(1, sorted.len()) - 1])
}

/// Fills the frame statistics from frame times in ms. Lows are FPS at the 99th / 99.9th percentile frame time.
pub fn frame_stats(r: &mut BenchResult, ft: &[f64]) {
    let mut s: Vec<f64> = ft.iter().cloned().filter(|x| x.is_finite() && *x > 0.0 && *x < 5000.0).collect();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    r.frames = s.len() as u64;
    r.avg_fps = mean(&s).map(|m| 1000.0 / m);
    r.ft_p50 = pct(&s, 50.0);
    r.ft_p95 = pct(&s, 95.0);
    r.ft_p99 = pct(&s, 99.0);
    r.ft_max = s.last().cloned();
    r.low1_fps = r.ft_p99.map(|x| 1000.0 / x);
    r.low01_fps = pct(&s, 99.9).map(|x| 1000.0 / x);
}

/// Frame times of larp.exe from a PresentMon CSV (column names differ between versions).
pub fn presentmon_frametimes(csv: &str) -> Vec<f64> {
    let mut lines = csv.lines();
    let Some(head) = lines.next() else { return vec![] };
    let cols: Vec<&str> = head.split(',').map(|c| c.trim()).collect();
    let find = |names: &[&str]| cols.iter().position(|c| names.iter().any(|n| c.eq_ignore_ascii_case(n)));
    let Some(ft) = find(&["MsBetweenPresents", "FrameTime", "msBetweenPresents"]) else { return vec![] };
    let app = find(&["Application", "ProcessName"]);
    lines
        .filter_map(|l| {
            let f: Vec<&str> = l.split(',').collect();
            if let Some(a) = app {
                if !f.get(a).map(|x| x.to_ascii_lowercase().contains("larp")).unwrap_or(true) {
                    return None;
                }
            }
            f.get(ft)?.trim().parse::<f64>().ok()
        })
        .collect()
}

// ---------- samplers ----------

#[cfg(windows)]
mod thermal {
    use windows_sys::Win32::System::Performance::*;

    /// The ACPI thermal zone the firmware publishes (\_TZ.THRM on this laptop): an approximation of
    /// the APU temperature, readable without admin rights or drivers.
    pub struct Zone {
        q: isize,
        c: isize,
    }

    impl Zone {
        pub fn open() -> Option<Zone> {
            unsafe {
                let mut q = 0isize;
                if PdhOpenQueryW(std::ptr::null(), 0, &mut q) != 0 {
                    return None;
                }
                let path: Vec<u16> = "\\Thermal Zone Information(*)\\Temperature\0".encode_utf16().collect();
                let mut c = 0isize;
                if PdhAddEnglishCounterW(q, path.as_ptr(), 0, &mut c) != 0 {
                    PdhCloseQuery(q);
                    return None;
                }
                PdhCollectQueryData(q);
                Some(Zone { q, c })
            }
        }

        /// Hottest zone in °C.
        pub fn read(&self) -> Option<f64> {
            unsafe {
                if PdhCollectQueryData(self.q) != 0 {
                    return None;
                }
                let (mut size, mut count) = (0u32, 0u32);
                let r = PdhGetFormattedCounterArrayW(self.c, PDH_FMT_DOUBLE, &mut size, &mut count, std::ptr::null_mut());
                if r != PDH_MORE_DATA || size == 0 {
                    return None;
                }
                let mut buf = vec![0u8; size as usize];
                let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
                if PdhGetFormattedCounterArrayW(self.c, PDH_FMT_DOUBLE, &mut size, &mut count, items) != 0 {
                    return None;
                }
                let mut best: Option<f64> = None;
                for i in 0..count as usize {
                    let it = &*items.add(i);
                    if it.FmtValue.CStatus != 0 {
                        continue;
                    }
                    let k = it.FmtValue.Anonymous.doubleValue;
                    let c = k - 273.15;
                    if (5.0..120.0).contains(&c) {
                        best = Some(best.map_or(c, |b: f64| b.max(c)));
                    }
                }
                best
            }
        }
    }

    impl Drop for Zone {
        fn drop(&mut self) {
            unsafe {
                PdhCloseQuery(self.q);
            }
        }
    }
}

fn hidden(exe: &Path) -> std::process::Command {
    let mut c = std::process::Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

#[derive(Default)]
struct Gpu {
    temp: Vec<f64>,
    vram: Vec<f64>,
    util: Vec<f64>,
    power: Vec<f64>,
}

pub struct Request {
    pub paths: Paths,
    pub app_dir: PathBuf,
    pub presentmon: PathBuf,
    pub label: String,
    pub seconds: u32,
    pub console: String,
    pub profile: String,
    pub port: String,
    /// The game process to measure: larp.exe, darner.exe or victory.exe.
    pub process: String,
}

/// Runs in its own thread for `seconds`, then saves the result. The game must already be running.
pub fn run(req: Request, shared: Shared) {
    let res = run_inner(&req, &shared);
    let mut st = shared.lock().unwrap();
    st.running = false;
    match res {
        Ok(r) => {
            st.last = Some(r);
            st.error = None;
        }
        Err(e) => st.error = Some(e),
    }
}

fn run_inner(req: &Request, shared: &Shared) -> Res<BenchResult> {
    let stamp = crate::util::stamp();
    fs::create_dir_all(dir(&req.app_dir)).map_err(err("crear la carpeta de benchmarks"))?;
    let samples_before = crate::perf::report(&req.paths).samples.len();

    // Frame times: PresentMon on larp.exe for exactly the benchmark's length.
    let csv = std::env::temp_dir().join(format!("ocaso-presentmon-{stamp}.csv"));
    let pm = if req.presentmon.is_file() {
        hidden(&req.presentmon)
            .args(["--process_name", &req.process, "--timed", &req.seconds.to_string(), "--terminate_after_timed", "--stop_existing_session", "--session_name", "Ocaso", "--output_file"])
            .arg(&csv)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .ok()
    } else {
        None
    };

    // GPU: one nvidia-smi process printing a line per second.
    let gpu = Arc::new(Mutex::new(Gpu::default()));
    let smi = hidden(Path::new("nvidia-smi.exe"))
        .args(["--query-gpu=temperature.gpu,memory.used,utilization.gpu,power.draw", "--format=csv,noheader,nounits", "-lms", "1000"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok();
    let mut smi = smi;
    if let Some(out) = smi.as_mut().and_then(|c| c.stdout.take()) {
        let g = gpu.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let f: Vec<f64> = line.split(',').map(|x| x.trim().parse::<f64>().unwrap_or(f64::NAN)).collect();
                let mut g = g.lock().unwrap();
                if let Some(v) = f.first().filter(|v| v.is_finite()) { g.temp.push(*v); }
                if let Some(v) = f.get(1).filter(|v| v.is_finite()) { g.vram.push(*v); }
                if let Some(v) = f.get(2).filter(|v| v.is_finite()) { g.util.push(*v); }
                if let Some(v) = f.get(3).filter(|v| v.is_finite()) { g.power.push(*v); }
            }
        });
    }

    // RAM, the game's memory and the CPU zone temperature, once a second.
    let mut sys = sysinfo::System::new();
    #[cfg(windows)]
    let zone = thermal::Zone::open();
    let (mut ram, mut game_ram, mut cpu_t) = (vec![], vec![], vec![]);
    let start = Instant::now();
    let total = Duration::from_secs(req.seconds as u64);
    while start.elapsed() < total {
        std::thread::sleep(Duration::from_secs(1));
        if crate::util::any_port_running().is_none() {
            break;
        }
        sys.refresh_memory();
        ram.push((sys.total_memory() - sys.available_memory()) as f64 / 1048576.0);
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        let gm: u64 = sys.processes().values().filter(|p| p.name().to_string_lossy().eq_ignore_ascii_case(&req.process)).map(|p| p.memory()).sum();
        if gm > 0 {
            game_ram.push(gm as f64 / 1048576.0);
        }
        #[cfg(windows)]
        if let Some(t) = zone.as_ref().and_then(|z| z.read()) {
            cpu_t.push(t);
        }
        shared.lock().unwrap().elapsed = start.elapsed().as_secs() as u32;
    }
    let played = start.elapsed().as_secs() as u32;
    if let Some(mut c) = smi {
        let _ = c.kill();
        let _ = c.wait();
    }

    let mut r = BenchResult {
        file: format!("{stamp}.json"),
        label: req.label.clone(),
        mode: req.console.clone(),
        created: chrono::Local::now().format("%d/%m/%Y %H:%M").to_string(),
        seconds: played,
        profile: req.profile.clone(),
        console: req.console.clone(),
        port: req.port.clone(),
        ..Default::default()
    };
    let mut pm_note = String::new();
    if let Some(mut c) = pm {
        // PresentMon stops by itself after --timed; give it a moment to flush the file.
        let deadline = Instant::now() + Duration::from_secs(15);
        while Instant::now() < deadline && matches!(c.try_wait(), Ok(None)) {
            std::thread::sleep(Duration::from_millis(250));
        }
        if matches!(c.try_wait(), Ok(None)) {
            let _ = c.kill();
        }
        let mut errtext = String::new();
        if let Some(mut e) = c.stderr.take() {
            use std::io::Read;
            let _ = e.read_to_string(&mut errtext);
        }
        let text = fs::read_to_string(&csv).unwrap_or_default();
        let _ = fs::remove_file(&csv);
        let ft = presentmon_frametimes(&text);
        if ft.len() > 30 {
            r.frames_source = "PresentMon".into();
            frame_stats(&mut r, &ft);
        } else if errtext.to_ascii_lowercase().contains("access") || errtext.to_ascii_lowercase().contains("permission") || errtext.contains("Performance Log Users") {
            pm_note = "PresentMon no tiene permiso: tu cuenta tiene que estar en el grupo «Performance Log Users» (lo añade la instalación del modo consola).".into();
        } else {
            pm_note = format!("PresentMon no registró fotogramas de {}.", req.process);
        }
    }
    if r.frames_source.is_empty() && req.process == "larp.exe" {
        // larp's own log: per-sample fps and its frame pacing percentiles, only what came after the start.
        let rep = crate::perf::report(&req.paths);
        let fps: Vec<f64> = rep.samples.iter().skip(samples_before).map(|s| s.fps).filter(|x| *x > 0.0).collect();
        r.frames_source = "log de larp".into();
        r.avg_fps = mean(&fps);
        let pace = rep.pacing.iter().rev().take(((played / 5).max(1)) as usize).collect::<Vec<_>>();
        let p99 = pace.iter().map(|p| p.p99).filter(|x| *x > 0.0).collect::<Vec<_>>();
        let p95 = pace.iter().map(|p| p.p95).filter(|x| *x > 0.0).collect::<Vec<_>>();
        let med = pace.iter().map(|p| p.median).filter(|x| *x > 0.0).collect::<Vec<_>>();
        r.ft_p50 = mean(&med);
        r.ft_p95 = mean(&p95);
        r.ft_p99 = mean(&p99);
        r.ft_max = max(&pace.iter().map(|p| p.longest).collect::<Vec<_>>());
        r.low1_fps = r.ft_p99.map(|x| 1000.0 / x);
        r.frames = pace.iter().map(|p| p.frames as u64).sum();
        r.frames_note = if pm_note.is_empty() {
            "Aproximado con el log de larp: FPS por muestra y percentiles de presentación cada pocos segundos.".into()
        } else {
            format!("{pm_note} Aproximado con el log de larp.")
        };
    } else if r.frames_source.is_empty() {
        r.frames_note = if pm_note.is_empty() { "Sin fotogramas: este port no deja log de fps y PresentMon no está.".into() } else { pm_note.clone() };
    }
    r.ram_used_avg_mb = mean(&ram);
    r.ram_used_max_mb = max(&ram);
    r.game_ram_max_mb = max(&game_ram);
    let g = gpu.lock().unwrap();
    r.vram_avg_mb = mean(&g.vram);
    r.vram_max_mb = max(&g.vram);
    r.gpu_util_avg = mean(&g.util);
    r.gpu_temp_avg = mean(&g.temp);
    r.gpu_temp_max = max(&g.temp);
    r.gpu_power_avg = mean(&g.power);
    r.cpu_temp_avg = mean(&cpu_t);
    r.cpu_temp_max = max(&cpu_t);
    if played < 10 {
        return Err("el juego se cerró antes de 10 segundos: no hay datos suficientes".into());
    }
    fs::write(dir(&req.app_dir).join(&r.file), serde_json::to_string_pretty(&r).unwrap()).map_err(err("guardar el benchmark"))?;
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_and_csv() {
        let csv = "Application,ProcessID,MsBetweenPresents,MsBetweenDisplayChange\nlarp.exe,1,16.6,16.6\nlarp.exe,1,16.8,16.6\nother.exe,2,5,5\nlarp.exe,1,33.4,33.3\n";
        let ft = presentmon_frametimes(csv);
        assert_eq!(ft, vec![16.6, 16.8, 33.4]);
        let mut r = BenchResult::default();
        let many: Vec<f64> = (0..1000).map(|i| if i % 100 == 0 { 40.0 } else { 16.0 }).collect();
        frame_stats(&mut r, &many);
        assert_eq!(r.frames, 1000);
        assert!((r.avg_fps.unwrap() - 1000.0 / 16.24).abs() < 0.01);
        assert_eq!(r.ft_p50, Some(16.0));
        assert_eq!(r.ft_p99, Some(16.0));
        assert_eq!(r.low01_fps, Some(25.0));
        assert_eq!(r.ft_max, Some(40.0));
    }

    #[cfg(windows)]
    #[test]
    fn thermal_zone_reads() {
        let z = thermal::Zone::open();
        println!("zone: {:?}", z.as_ref().and_then(|z| z.read()));
    }
}
