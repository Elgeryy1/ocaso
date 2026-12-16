//! Hardware detection, memory pressure, heavy processes, diagnostics and the desktop shortcut.

use crate::perf;
use crate::util::{count_files, err, hidden_command, larp_running, Paths, Res, TITLE_EXE};
use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use sysinfo::{MemoryRefreshKind, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};

#[derive(Serialize, Default, Clone)]
pub struct Gpu {
    pub name: String,
    pub vram_mb: u32,
    pub vram_used_mb: u32,
    pub driver: String,
    pub temp_c: Option<f32>,
}

#[derive(Serialize, Default)]
pub struct Hardware {
    pub cpu: String,
    pub cores: usize,
    pub ram_mb: u64,
    pub ram_free_mb: u64,
    pub commit_limit_mb: u64,
    pub commit_used_mb: u64,
    pub os: String,
    pub host: String,
    pub gpus: Vec<Gpu>,
    pub nvidia: bool,
    pub rtx_gen: Option<u32>,
}

#[derive(Serialize)]
pub struct HeavyProcess {
    pub pid: u32,
    pub name: String,
    pub mb: u64,
    pub closable: bool,
}

#[cfg(windows)]
fn commit() -> (u64, u64) {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    if unsafe { GlobalMemoryStatusEx(&mut m) } != 0 {
        let limit = m.ullTotalPageFile / 1_048_576;
        let used = (m.ullTotalPageFile - m.ullAvailPageFile) / 1_048_576;
        (limit, used)
    } else {
        (0, 0)
    }
}
#[cfg(not(windows))]
fn commit() -> (u64, u64) {
    (0, 0)
}

/// How long one nvidia-smi answer serves: «diagnóstico» alone asked it three times in a row, and
/// each is a new process that starts NVML (0.1-0.3 s). Names, VRAM and driver do not change;
/// the VRAM in use and the temperature are at most this old.
const SMI_FRESH: std::time::Duration = std::time::Duration::from_secs(10);

fn nvidia_smi() -> Vec<Gpu> {
    static LAST: std::sync::Mutex<Option<(std::time::Instant, Vec<Gpu>)>> = std::sync::Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    if let Some((at, gpus)) = last.as_ref() {
        if at.elapsed() < SMI_FRESH {
            return gpus.clone();
        }
    }
    let gpus = nvidia_smi_now();
    *last = Some((std::time::Instant::now(), gpus.clone()));
    gpus
}

fn nvidia_smi_now() -> Vec<Gpu> {
    let out = hidden_command("nvidia-smi")
        .args(["--query-gpu=name,memory.total,memory.used,driver_version,temperature.gpu", "--format=csv,noheader,nounits"])
        .output();
    let Ok(out) = out else { return vec![] };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(',').map(|s| s.trim()).collect();
            if f.len() < 5 {
                return None;
            }
            Some(Gpu {
                name: f[0].into(),
                vram_mb: f[1].parse().unwrap_or(0),
                vram_used_mb: f[2].parse().unwrap_or(0),
                driver: f[3].into(),
                temp_c: f[4].parse().ok(),
            })
        })
        .collect()
}

pub fn hardware() -> Hardware {
    let sys = System::new_with_specifics(
        RefreshKind::nothing().with_memory(MemoryRefreshKind::everything()).with_cpu(sysinfo::CpuRefreshKind::nothing()),
    );
    let cpu = sys.cpus().first().map(|c| c.brand().trim().to_string()).unwrap_or_default();
    let (commit_limit_mb, commit_used_mb) = commit();
    let gpus = nvidia_smi();
    let rtx_gen = gpus.iter().find_map(|g| {
        let up = g.name.to_uppercase();
        let i = up.find("RTX ")?;
        let num: String = up[i + 4..].chars().take_while(|c| c.is_ascii_digit()).collect();
        num.get(0..2).and_then(|d| d.parse::<u32>().ok()).map(|d| d / 10 * 10)
    });
    Hardware {
        cpu,
        cores: sys.cpus().len(),
        ram_mb: sys.total_memory() / 1_048_576,
        ram_free_mb: sys.available_memory() / 1_048_576,
        commit_limit_mb,
        commit_used_mb,
        os: format!("{} {}", System::name().unwrap_or_default(), System::os_version().unwrap_or_default()),
        host: System::host_name().unwrap_or_default(),
        nvidia: !gpus.is_empty(),
        gpus,
        rtx_gen,
    }
}

const PROTECTED: &[&str] = &[
    "system", "registry", "smss.exe", "csrss.exe", "wininit.exe", "winlogon.exe", "services.exe", "lsass.exe",
    "svchost.exe", "dwm.exe", "explorer.exe", "memory compression", "msmpeng.exe", "fontdrvhost.exe",
    "sihost.exe", "ctfmon.exe", "searchhost.exe", "startmenuexperiencehost.exe", "audiodg.exe", "larp.exe",
    "ocaso.exe", "gta6-enhanced.exe", "msedgewebview2.exe", "nvcontainer.exe", "nvdisplay.container.exe", "securityhealthservice.exe",
];

pub fn heavy_processes(limit: usize) -> Vec<HeavyProcess> {
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_memory());
    let me = std::process::id();
    let mut v: Vec<HeavyProcess> = sys
        .processes()
        .values()
        .map(|p| {
            let name = p.name().to_string_lossy().into_owned();
            let lname = name.to_lowercase();
            HeavyProcess {
                pid: p.pid().as_u32(),
                closable: p.pid().as_u32() != me && !PROTECTED.contains(&lname.as_str()),
                name,
                mb: p.memory() / 1_048_576,
            }
        })
        .collect();
    v.sort_by(|a, b| b.mb.cmp(&a.mb));
    v.truncate(limit);
    v
}

pub fn end_process(pid: u32) -> Res<()> {
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let p = sys.process(sysinfo::Pid::from_u32(pid)).ok_or("ese proceso ya no existe")?;
    let lname = p.name().to_string_lossy().to_lowercase();
    if PROTECTED.contains(&lname.as_str()) || pid == std::process::id() {
        return Err(format!("{lname} es del sistema o del juego: el launcher no lo cierra"));
    }
    if p.kill() { Ok(()) } else { Err("Windows no dejó cerrar ese proceso".into()) }
}

// ---------- diagnostics ----------

#[derive(Serialize)]
pub struct Check {
    pub id: String,
    pub title: String,
    pub status: String, // ok | warn | fail | info
    pub detail: String,
    pub action: Option<String>,
}

fn check(id: &str, title: &str, status: &str, detail: String, action: Option<&str>) -> Check {
    Check { id: id.into(), title: title.into(), status: status.into(), detail, action: action.map(|s| s.into()) }
}

pub fn build_info(paths: &Paths) -> (String, String) {
    let text = fs::read(paths.root.join("BUILD.txt")).map(|b| crate::util::decode_text(&b)).unwrap_or_default();
    let line = text.lines().next().unwrap_or("").trim().to_string();
    let sha = text
        .lines()
        .find_map(|l| l.strip_prefix("larp.exe SHA-256:"))
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    (line, sha)
}

pub fn version_of(build_line: &str) -> String {
    build_line
        .split_whitespace()
        .find(|w| w.starts_with('v') && w[1..].starts_with(|c: char| c.is_ascii_digit()))
        .unwrap_or("")
        .to_string()
}

/// Pipelines compiled in earlier runs, as LarpCity itself reports them in the last log.
/// Falls back to counting the blob files in cache\pipelines when there is no log yet.
pub fn pipeline_count(paths: &Paths) -> u64 {
    perf::read_log_text(paths)
        .and_then(|(t, _)| perf::pipelines_listed(&t))
        .unwrap_or_else(|| count_files(&paths.cache().join("pipelines")))
}

pub fn diagnose(paths: &Paths, deep: bool) -> Vec<Check> {
    let mut v = vec![];
    // 1. larp.exe matches BUILD.txt (VODKA: vodka.exe and the runtimes Ocaso installs for it)
    let (line, sha) = build_info(paths);
    if paths.vodka {
        let missing = crate::vodka::missing(&paths.root);
        if !paths.larp_exe().is_file() {
            v.push(check("larp", "VODKA", "fail", "falta vodka.exe: vuelve a instalar VODKA desde «ports».".into(), Some("open_root")));
        } else if !missing.is_empty() {
            v.push(check("larp", "VODKA", "fail", format!("faltan componentes: {}. En «ports», «configurar» en VODKA.", missing.iter().map(|p| p.title).collect::<Vec<_>>().join(", ")), None));
        } else {
            v.push(check("larp", "VODKA", "ok", "vodka.exe y sus componentes (Direct3D 12, SDL3, DLSS, FSR y Streamline) comprobados con su SHA-256.".into(), None));
        }
    } else { match crate::runtimes::sha256_file(&paths.larp_exe()).ok_or_else(|| fs::File::open(paths.larp_exe()).err().map(|e| e.to_string()).unwrap_or_else(|| "no se pudo leer".into())) {
        // remembered by size and date (runtimes::sha256_file): 18 MB not hashed on every visit
        Ok(got) => {
            if !sha.is_empty() && got == sha {
                v.push(check("larp", "LarpCity", "ok", format!("{line}. larp.exe coincide con el SHA-256 de BUILD.txt."), None));
            } else if sha.is_empty() {
                v.push(check("larp", "LarpCity", "warn", format!("{line}. BUILD.txt no trae SHA-256 para comprobar larp.exe."), None));
            } else {
                v.push(check("larp", "LarpCity", "fail", "larp.exe no coincide con el SHA-256 de BUILD.txt: puede estar dañado o cambiado.".into(), Some("open_root")));
            }
        }
        Err(e) => v.push(check("larp", "LarpCity", "fail", format!("no se puede leer larp.exe: {e}"), Some("open_root"))),
    } }
    // 2. game folder
    match paths.game_dir() {
        Ok(d) if d.join(TITLE_EXE).is_file() => v.push(check("game", "Carpeta del juego", "ok", format!("{} con {TITLE_EXE}.", d.display()), None)),
        Ok(d) => v.push(check("game", "Carpeta del juego", "fail", format!("{} no tiene {TITLE_EXE}. En «ports», pulsa «configurar» y elige la carpeta del juego.", d.display()), Some("open_root"))),
        Err(e) => v.push(check("game", "Carpeta del juego", "fail", e, Some("open_root"))),
    }
    // 3. cache
    let cache = paths.cache();
    let parts = ["pipelines", "shaders", "dstorage"];
    let missing: Vec<&str> = parts.iter().copied().filter(|p| !cache.join(p).is_dir()).collect();
    if missing.is_empty() {
        let detail = if deep {
            format!("{} pipelines de partidas anteriores según el último log ({} archivos en cache\\pipelines). El launcher nunca borra ni mueve la caché.", fmt_thousands(pipeline_count(paths)), fmt_thousands(count_files(&paths.cache().join("pipelines"))))
        } else {
            "cache\\pipelines, shaders y dstorage están en su sitio. El launcher nunca borra ni mueve la caché.".into()
        };
        v.push(check("cache", "Caché de shaders y pipelines", "ok", detail, Some("count_pipelines")));
    } else {
        v.push(check("cache", "Caché de shaders y pipelines", "warn", format!("faltan en cache\\: {}. El primer arranque los compilará (puede tardar 30 a 60 minutos).", missing.join(", ")), None));
    }
    // 4. log based
    let rep = perf::report(paths);
    if rep.found {
        let rec = crate::setup::recommended_heap(nvidia_smi().iter().map(|g| g.vram_mb).max().unwrap_or(0));
        match rep.shader_heap_mib {
            Some(m) if m >= rec => v.push(check("heap", "Memoria de shaders de NVIDIA", "ok", format!("{m} MiB, como recomienda LarpCity para tu gráfica."), None)),
            Some(m) => v.push(check("heap", "Memoria de shaders de NVIDIA", "warn", format!("{m} MiB. LarpCity recomienda {rec} MiB para tu gráfica, para evitar el cierre 0x887A0005 (Device Lost). Ocaso lo cambia: Windows te pedirá permiso."), Some("nv_profile"))),
            None => v.push(check("heap", "Memoria de shaders de NVIDIA", "info", "el último log no dice el tamaño.".into(), None)),
        }
        let pressure = rep.warnings.iter().filter(|w| w.contains("commit headroom")).count();
        let lost = rep.errors.iter().chain(rep.warnings.iter()).any(|l| l.contains("0x887A0005") || l.to_lowercase().contains("device lost"));
        if lost {
            v.push(check("lost", "Última sesión", "fail", "la gráfica se perdió (Device Lost). Sube la memoria de shaders a 2048 MiB y actualiza el driver.".into(), Some("nv_profile")));
        }
        if pressure > 0 {
            v.push(check("commit", "Memoria en la última sesión", "warn", format!("LarpCity avisó {pressure} veces de que Windows se quedaba sin memoria comprometida. Cierra programas pesados antes de jugar o baja stream_budget."), Some("processes")));
        }
        v.push(check(
            "log",
            "Último registro",
            if rep.errors.is_empty() { "ok" } else { "warn" },
            format!(
                "{}: {} avisos y {} errores. {}",
                rep.modified.clone().unwrap_or_default(),
                rep.warnings.len(),
                rep.errors.len(),
                if rep.exit_line.is_empty() { String::new() } else { format!("Final: {}", rep.exit_line) }
            ),
            Some("open_logs"),
        ));
    } else {
        v.push(check("log", "Último registro", "info", "aún no hay logs\\play.log: aparecerá tras la primera partida.".into(), None));
    }
    // 5. memory now
    let hw = hardware();
    if hw.commit_limit_mb > 0 {
        let free = hw.commit_limit_mb.saturating_sub(hw.commit_used_mb);
        let st = if free < 8192 { "warn" } else { "ok" };
        v.push(check("mem", "Memoria ahora", st, format!(
            "{} MB de RAM libres; memoria comprometida {} de {} MB. El juego llega a usar más de 10 GB.",
            hw.ram_free_mb, hw.commit_used_mb, hw.commit_limit_mb
        ), Some("processes")));
    }
    // 6. controls / options
    let controls = paths.controls_ini();
    v.push(if controls.is_file() {
        check("controls", "Controles", "ok", "controls.ini propio: el launcher lo conserva y solo cambia lo que edites.".into(), None)
    } else {
        check("controls", "Controles", "info", "sin controls.ini: LarpCity usa su perfil clásico.".into(), None)
    });
    if larp_running().is_some() {
        v.push(check("running", "Juego", "info", "LarpCity está abierto ahora mismo.".into(), None));
    }
    v
}

pub fn fmt_thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// larp.exe zip-logs, run in the Larp folder; returns its output.
pub fn zip_logs(paths: &Paths) -> Res<String> {
    // vodka.exe has no zip-logs command (VODKA 0.7.5, apps/larp/src/main.rs): Ocaso builds the
    // report itself, with private paths taken out.
    if paths.vodka {
        return crate::vodka_diag::zip_report(paths);
    }
    let out = hidden_command(paths.larp_exe())
        .arg("zip-logs")
        .current_dir(&paths.root)
        .env("LARP_DATA_DIR", paths.data_dir(crate::util::Profile::Main))
        .env("LARP_CACHE_DIR", paths.cache())
        .output()
        .map_err(err("ejecutar larp.exe zip-logs"))?;
    let mut s = String::from_utf8_lossy(&out.stdout).into_owned();
    s.push_str(&String::from_utf8_lossy(&out.stderr));
    Ok(s.trim().to_string())
}

/// Sets the shader heap LarpCity recommends for this card, elevated; Windows asks the user.
pub fn nv_profile(paths: &Paths) -> Res<()> {
    if paths.vodka {
        return Err("VODKA pone su perfil de NVIDIA él solo, antes de cada partida".into());
    }
    let mb = crate::setup::recommended_heap(nvidia_smi().iter().map(|g| g.vram_mb).max().unwrap_or(0));
    crate::setup::set_heap(&paths.larp_exe(), mb)
}

/// Desktop shortcut to this launcher with its own icon.
pub fn create_shortcut() -> Res<String> {
    let exe = std::env::current_exe().map_err(err("buscar el launcher"))?;
    let dir = exe.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
    // The paths travel in environment variables, never inside the script (PowerShell also takes
    // typographic quotes as quotes).
    let script = "$d=[Environment]::GetFolderPath('Desktop'); $l=Join-Path $d 'Ocaso.lnk'; \
         $s=(New-Object -ComObject WScript.Shell).CreateShortcut($l); $s.TargetPath=$env:OCASO_EXE; \
         $s.WorkingDirectory=$env:OCASO_DIR; $s.IconLocation=\"$env:OCASO_EXE,0\"; $s.Description='Ocaso, launcher para LarpCity'; $s.Save(); $l";
    let out = hidden_command("powershell").args(["-NoProfile", "-Command", script]).env("OCASO_EXE", &exe).env("OCASO_DIR", &dir).output().map_err(err("crear el acceso directo"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}
