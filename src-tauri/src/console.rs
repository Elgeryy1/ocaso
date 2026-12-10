//! Console Mode: the launcher as the whole screen of a dedicated Windows account.
//! Started with --console by the console shell supervisor (ocaso-consola.exe), which
//! restarts it if it dies and watches the heartbeat written here.

use crate::util::{err, Res};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

pub fn is_console() -> bool {
    std::env::args().any(|a| a == "--console")
}

/// Machine-wide settings the console account reads (it cannot see the main account's config).
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct MachineConfig {
    pub larp_root: String,
    pub console_user: String,
}

const LEGACY_MACHINE_DIR: &str = "GTA VI Enhanced";

pub fn machine_dir() -> PathBuf {
    let base = PathBuf::from(std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into()));
    // A console install made before the rename keeps its folder (see common.ps1).
    let legacy = base.join(LEGACY_MACHINE_DIR);
    if legacy.join("console-install.json").is_file() {
        return legacy;
    }
    base.join("Ocaso")
}

pub fn machine_config() -> Option<MachineConfig> {
    let text = fs::read_to_string(machine_dir().join("console.json")).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

pub fn heartbeat_path() -> PathBuf {
    std::env::temp_dir().join("ocaso-consola-heartbeat")
}

/// Every few seconds, so the supervisor can tell a hung launcher from a busy one.
pub fn start_heartbeat() {
    std::thread::spawn(|| loop {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let _ = fs::write(heartbeat_path(), now.to_string());
        std::thread::sleep(std::time::Duration::from_secs(5));
    });
}

/// Shut down, restart, or sign out of this account (back to the Windows sign-in screen).
pub fn power(action: &str) -> Res<()> {
    let args: &[&str] = match action {
        "shutdown" => &["/s", "/t", "0"],
        "restart" => &["/r", "/t", "0"],
        "logoff" => &["/l"],
        _ => return Err("acción de energía desconocida".into()),
    };
    if crate::util::larp_running().is_some() {
        return Err("cierra antes el juego: así se guarda bien la partida".into());
    }
    let mut cmd = std::process::Command::new("shutdown.exe");
    cmd.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let st = cmd.status().map_err(err("pedir a Windows que apague"))?;
    if st.success() { Ok(()) } else { Err(format!("Windows no aceptó la orden ({st})")) }
}

// ---------- setup from the main account ----------

#[derive(Serialize, Default, Clone, Debug)]
pub struct ConsoleSetup {
    pub installed: bool,
    pub user: String,
    pub installed_at: String,
    /// The next start signs straight into the console account.
    pub autologon_pending: bool,
    /// The scripts and the shell ship with this launcher.
    pub available: bool,
}

fn reg_value(name: &str) -> Option<String> {
    let out = crate::util::hidden_command("reg.exe")
        .args(["query", r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon", "/v", name])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.lines().find(|l| l.trim_start().starts_with(name)).and_then(|l| l.split_whitespace().nth(2).map(|s| s.to_string()))
}

pub fn setup_status(resources: &std::path::Path) -> ConsoleSetup {
    let mut s = ConsoleSetup { available: resources.join("instalar-modo-consola.ps1").is_file() && resources.join("ocaso-consola.exe").is_file(), ..Default::default() };
    if let Ok(text) = fs::read_to_string(machine_dir().join("console-install.json")) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}')) {
            s.installed = v.get("installed").and_then(|x| x.as_str()).is_some();
            s.user = v.get("user").and_then(|x| x.as_str()).unwrap_or("Consola").to_string();
            s.installed_at = v.get("installed").and_then(|x| x.as_str()).unwrap_or_default().replace('T', " ");
        }
    }
    if s.installed {
        s.autologon_pending = reg_value("AutoAdminLogon").as_deref() == Some("1")
            && reg_value("DefaultUserName").map(|u| u.eq_ignore_ascii_case(&s.user)).unwrap_or(false)
            && reg_value("AutoLogonCount").map(|c| c != "0x0").unwrap_or(false);
    }
    s
}

/// Opens one of the console scripts in a PowerShell window with administrator rights.
/// Windows shows its own permission prompt: the player accepts it, never this code.
#[cfg(windows)]
pub fn run_elevated(script: &std::path::Path, args: &[(&str, String)]) -> Res<()> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let mut params = format!("-NoProfile -ExecutionPolicy Bypass -File \"{}\"", script.display());
    for (k, v) in args {
        if v.contains('"') {
            return Err("ruta no válida".into());
        }
        if v.is_empty() {
            params.push_str(&format!(" -{k}"));
        } else {
            params.push_str(&format!(" -{k} \"{}\"", v.trim_end_matches('\\')));
        }
    }
    let (verb, exe, p) = (wide("runas"), wide("powershell.exe"), wide(&params));
    let r = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), exe.as_ptr(), p.as_ptr(), std::ptr::null(), 1) } as isize;
    if r <= 32 {
        return Err(if r == 5 { "Windows no dio permiso (se canceló la ventana de permisos)".into() } else { format!("no se pudo abrir el script ({r})") });
    }
    Ok(())
}

// ---------- G-Helper ----------

#[derive(Serialize, Default, Clone, Debug)]
pub struct GHelper {
    pub installed: bool,
    pub running: bool,
    pub performance: String,
    pub gpu: String,
}

fn ghelper_config() -> Option<serde_json::Value> {
    let p = PathBuf::from(std::env::var("APPDATA").ok()?).join("GHelper").join("config.json");
    let text = fs::read_to_string(p).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

pub fn ghelper_status() -> GHelper {
    let Some(c) = ghelper_config() else { return GHelper::default() };
    let perf = c.get("performance_mode").and_then(|v| v.as_i64()).unwrap_or(-1);
    let performance = match perf {
        0 => "equilibrado".to_string(),
        1 => "turbo".to_string(),
        2 => "silencioso".to_string(),
        n if n >= 3 => c.get(format!("mode_name_{n}")).and_then(|v| v.as_str()).unwrap_or("personalizado").to_string(),
        _ => "desconocido".to_string(),
    };
    let gpu = match c.get("gpu_mode").and_then(|v| v.as_i64()) {
        Some(0) => "eco",
        Some(1) => "estándar",
        Some(2) => "ultimate",
        _ => "desconocido",
    }
    .to_string();
    let mut sys = sysinfo::System::new();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    let running = sys.processes().values().any(|p| p.name().to_string_lossy().eq_ignore_ascii_case("GHelper.exe"));
    GHelper { installed: true, running, performance, gpu }
}
