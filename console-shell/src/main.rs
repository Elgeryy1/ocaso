//! The shell of the "Consola" Windows account (set per user with the CustomShell policy).
//! It starts Ocaso in console mode and keeps it alive:
//! - the launcher exits with code 0 when the player chooses to leave: sign out;
//! - it crashes or hangs (no heartbeat for 45 s while no game runs): start it again;
//! - three failures within two minutes: ask whether to retry or sign out.
//! Ctrl+Alt+Del keeps working throughout (Task Manager, sign out, switch user).
#![windows_subsystem = "windows"]

use std::path::PathBuf;
use std::process::{Child, Command};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows_sys::Win32::System::Shutdown::{ExitWindowsEx, EWX_LOGOFF, SHTDN_REASON_FLAG_PLANNED};
use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, IDYES, MB_ICONWARNING, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn log(msg: &str) {
    let p = std::env::temp_dir().join("ocaso-consola.log");
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut text = std::fs::read_to_string(&p).unwrap_or_default();
    if text.len() > 64 * 1024 {
        text = text[text.len() - 32 * 1024..].to_string();
    }
    text.push_str(&format!("{now} {msg}\r\n"));
    let _ = std::fs::write(&p, text);
}

/// OCASO_SHELL_DRYRUN=1: test runs that log what they would do instead of signing out or asking.
fn dry_run() -> bool {
    std::env::var("OCASO_SHELL_DRYRUN").map(|v| v == "1").unwrap_or(false)
}

fn sign_out() -> ! {
    log("sign out");
    if dry_run() {
        std::process::exit(0);
    }
    unsafe {
        ExitWindowsEx(EWX_LOGOFF, SHTDN_REASON_FLAG_PLANNED);
    }
    std::thread::sleep(Duration::from_secs(30));
    std::process::exit(0);
}

fn ask_retry(text: &str) -> bool {
    if dry_run() {
        log("would ask to retry; dry run answers no");
        return false;
    }
    let t = wide(text);
    let c = wide("Ocaso, modo consola");
    unsafe { MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), MB_YESNO | MB_ICONWARNING | MB_TOPMOST | MB_SETFOREGROUND) == IDYES }
}

/// The launcher beside this shell: ocaso.exe, or the executable of an install made before the
/// rename (same program, older name) until the next "reiniciar en modo consola" replaces it.
fn launcher() -> PathBuf {
    let me = std::env::current_exe().unwrap_or_default();
    let dir = me.parent().map(PathBuf::from).unwrap_or_default();
    ["ocaso.exe", LEGACY_LAUNCHER]
        .iter()
        .map(|n| dir.join(n))
        .find(|p| p.is_file())
        .unwrap_or_else(|| dir.join("ocaso.exe"))
}

const LEGACY_LAUNCHER: &str = "gta6-enhanced.exe";

fn heartbeat_age() -> Option<u64> {
    let s = std::fs::read_to_string(std::env::temp_dir().join("ocaso-consola-heartbeat")).ok()?;
    let t: u64 = s.trim().parse().ok()?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    Some(now.saturating_sub(t))
}

fn game_running() -> bool {
    // tasklist is always there; the console account has no explorer, but processes are processes.
    Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq larp.exe", "/NH"])
        .creation_flags_hidden()
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_ascii_lowercase().contains("larp.exe"))
        .unwrap_or(false)
}

trait Hidden {
    fn creation_flags_hidden(&mut self) -> &mut Self;
}
impl Hidden for Command {
    fn creation_flags_hidden(&mut self) -> &mut Self {
        use std::os::windows::process::CommandExt;
        self.creation_flags(0x0800_0000)
    }
}

fn start() -> Option<Child> {
    let exe = launcher();
    let _ = std::fs::remove_file(std::env::temp_dir().join("ocaso-consola-heartbeat"));
    match Command::new(&exe).arg("--console").current_dir(exe.parent().unwrap_or(&exe)).spawn() {
        Ok(c) => {
            log(&format!("started launcher pid {}", c.id()));
            Some(c)
        }
        Err(e) => {
            log(&format!("cannot start {}: {e}", exe.display()));
            None
        }
    }
}

fn main() {
    log("console shell up");
    let mut failures: Vec<Instant> = vec![];
    loop {
        let started = Instant::now();
        let code = match start() {
            Some(mut child) => loop {
                std::thread::sleep(Duration::from_secs(2));
                match child.try_wait() {
                    Ok(Some(st)) => break st.code(),
                    Ok(None) => {}
                    Err(_) => break None,
                }
                // Hung: the heartbeat stopped, after a grace period for the first start, and no game holds the screen.
                if started.elapsed() > Duration::from_secs(60) && heartbeat_age().map(|a| a > 45).unwrap_or(true) && !game_running() {
                    log("launcher stopped answering, restarting it");
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
            },
            None => None,
        };
        if code == Some(0) {
            sign_out();
        }
        log(&format!("launcher ended with {code:?}"));
        let now = Instant::now();
        failures.retain(|t| now.duration_since(*t) < Duration::from_secs(120));
        failures.push(now);
        if failures.len() >= 3 {
            let retry = ask_retry(
                "Ocaso se ha cerrado varias veces seguidas.\n\nSí: volver a intentarlo.\nNo: cerrar esta sesión y volver a la pantalla de inicio de Windows.",
            );
            if !retry {
                sign_out();
            }
            failures.clear();
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}
