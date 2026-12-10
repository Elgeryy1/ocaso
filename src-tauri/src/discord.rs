//! Discord Rich Presence over Discord's local IPC pipe (\\.\pipe\discord-ipc-N), the same
//! protocol the official SDKs use: a handshake with the application ID, then SET_ACTIVITY.
//! Nothing leaves the PC except through the Discord app the player already runs.
//!
//! Joining: when the player hosts co-op and allows it, the activity carries a party and a join
//! secret (the co-op invite). Discord hands that secret only to friends who press "Join", and
//! their Ocaso receives it as an ACTIVITY_JOIN event and fills in the invite.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs::File;
use std::io::{Read, Write};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Ocaso's own Discord application ("Ocaso"): what Discord shows as the game.
pub const OCASO_APP_ID: &str = "1580667426817966110";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct DiscordConfig {
    pub enabled: bool,
    /// Another application's ID, to show its name instead; empty uses Ocaso's own.
    pub app_id: String,
    /// Send the co-op invite as a join secret so friends can join from Discord.
    pub allow_join: bool,
}

enum Msg {
    Activity(Option<Value>),
    Config(DiscordConfig),
}

#[derive(Clone)]
pub struct Discord {
    tx: Sender<Msg>,
    pub state: Arc<Mutex<String>>,
}

impl Discord {
    /// Starts the background connection. `on_join` gets the join secret a friend's click sent.
    pub fn start(cfg: DiscordConfig, on_join: impl Fn(String) + Send + 'static) -> Discord {
        let (tx, rx) = channel::<Msg>();
        let state = Arc::new(Mutex::new(String::new()));
        let st = state.clone();
        std::thread::spawn(move || {
            let mut cfg = cfg;
            let mut conn: Option<File> = None;
            let mut current: Option<Value> = None;
            let mut dirty = true;
            let mut last_try = Instant::now() - Duration::from_secs(60);
            let mut nonce = 0u64;
            loop {
                match rx.recv_timeout(Duration::from_secs(2)) {
                    Ok(Msg::Activity(a)) => {
                        current = a;
                        dirty = true;
                    }
                    Ok(Msg::Config(c)) => {
                        if c != cfg {
                            conn = None;
                            last_try = Instant::now() - Duration::from_secs(60);
                        }
                        cfg = c;
                        dirty = true;
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => break,
                }
                let set = |s: &str| *st.lock().unwrap() = s.to_string();
                if !cfg.enabled {
                    conn = None;
                    set("");
                    continue;
                }
                if conn.is_none() {
                    if last_try.elapsed() < Duration::from_secs(20) {
                        continue;
                    }
                    last_try = Instant::now();
                    let id = if cfg.app_id.trim().is_empty() { OCASO_APP_ID } else { cfg.app_id.trim() };
                    match connect(id, cfg.allow_join, &mut nonce) {
                        Ok(c) => {
                            conn = Some(c);
                            dirty = true;
                            set("conectado");
                        }
                        Err(e) => {
                            set(&e);
                            continue;
                        }
                    }
                }
                let Some(c) = conn.as_mut() else { continue };
                if dirty {
                    nonce += 1;
                    let mut activity = current.clone().unwrap_or(Value::Null);
                    if !cfg.allow_join {
                        if let Some(o) = activity.as_object_mut() {
                            if o.remove("secrets").is_some() {
                                o.remove("party");
                                o.insert("buttons".into(), download_button());
                            }
                        }
                    }
                    let cmd = json!({ "cmd": "SET_ACTIVITY", "args": { "pid": std::process::id(), "activity": activity }, "nonce": nonce.to_string() });
                    if send(c, 1, &cmd).is_err() {
                        conn = None;
                        set("Discord se ha cerrado");
                        continue;
                    }
                    dirty = false;
                }
                // Whatever Discord sent: command answers, errors, and friends joining.
                loop {
                    match poll(c) {
                        Ok(Some((op, v))) => {
                            if op == 2 {
                                conn = None;
                                set(&format!("Discord cerró la conexión: {}", v.get("message").and_then(|m| m.as_str()).unwrap_or("")));
                                break;
                            }
                            if v.get("evt").and_then(|e| e.as_str()) == Some("ACTIVITY_JOIN") {
                                if let Some(s) = v.pointer("/data/secret").and_then(|s| s.as_str()) {
                                    on_join(s.to_string());
                                }
                            } else if v.get("evt").and_then(|e| e.as_str()) == Some("ERROR") {
                                set(&format!("Discord: {}", v.pointer("/data/message").and_then(|m| m.as_str()).unwrap_or("error")));
                            }
                        }
                        Ok(None) => break,
                        Err(_) => {
                            conn = None;
                            set("Discord se ha cerrado");
                            break;
                        }
                    }
                }
            }
        });
        Discord { tx, state }
    }

    pub fn set(&self, activity: Option<Value>) {
        let _ = self.tx.send(Msg::Activity(activity));
    }

    pub fn configure(&self, cfg: DiscordConfig) {
        let _ = self.tx.send(Msg::Config(cfg));
    }
}

fn send(f: &mut File, op: u32, v: &Value) -> std::io::Result<()> {
    let body = serde_json::to_vec(v)?;
    let mut buf = Vec::with_capacity(body.len() + 8);
    buf.extend_from_slice(&op.to_le_bytes());
    buf.extend_from_slice(&(body.len() as u32).to_le_bytes());
    buf.extend_from_slice(&body);
    f.write_all(&buf)?;
    f.flush()
}

fn read_frame(f: &mut File) -> std::io::Result<(u32, Value)> {
    let mut h = [0u8; 8];
    f.read_exact(&mut h)?;
    let op = u32::from_le_bytes(h[..4].try_into().unwrap());
    let len = u32::from_le_bytes(h[4..].try_into().unwrap()) as usize;
    if len > 1 << 20 {
        return Err(std::io::Error::other("trama demasiado grande"));
    }
    let mut b = vec![0u8; len];
    f.read_exact(&mut b)?;
    Ok((op, serde_json::from_slice(&b).unwrap_or(Value::Null)))
}

/// A frame if one is waiting, without blocking.
#[cfg(windows)]
fn poll(f: &mut File) -> std::io::Result<Option<(u32, Value)>> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::Pipes::PeekNamedPipe;
    let mut avail: u32 = 0;
    let ok = unsafe { PeekNamedPipe(f.as_raw_handle() as _, std::ptr::null_mut(), 0, std::ptr::null_mut(), &mut avail, std::ptr::null_mut()) };
    if ok == 0 {
        return Err(std::io::Error::last_os_error());
    }
    if avail < 8 {
        return Ok(None);
    }
    read_frame(f).map(Some)
}

#[cfg(not(windows))]
fn poll(_f: &mut File) -> std::io::Result<Option<(u32, Value)>> {
    Ok(None)
}

fn connect(app_id: &str, join: bool, nonce: &mut u64) -> Result<File, String> {
    if !app_id.chars().all(|c| c.is_ascii_digit()) || app_id.len() < 15 {
        return Err("el ID de aplicación son solo números (unos 19)".into());
    }
    let mut f = (0..10)
        .find_map(|i| std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{i}")).ok())
        .ok_or("Discord no está abierto")?;
    send(&mut f, 0, &json!({ "v": 1, "client_id": app_id })).map_err(|e| e.to_string())?;
    let (op, v) = read_frame(&mut f).map_err(|e| e.to_string())?;
    if op == 2 || v.get("evt").and_then(|e| e.as_str()) != Some("READY") {
        return Err(format!("Discord no acepta ese ID: {}", v.get("message").and_then(|m| m.as_str()).unwrap_or("respuesta inesperada")));
    }
    if join {
        *nonce += 1;
        send(&mut f, 1, &json!({ "cmd": "SUBSCRIBE", "evt": "ACTIVITY_JOIN", "nonce": nonce.to_string() })).map_err(|e| e.to_string())?;
    }
    Ok(f)
}

pub const REPO_URL: &str = "https://github.com/Elgeryy1/ocaso/releases/latest";
/// The game's logo (public domain, Wikimedia Commons).
const LOGO: &str = "https://upload.wikimedia.org/wikipedia/commons/thumb/d/d6/Grand_Theft_Auto_VI_logo_%28with_gradient%29.svg/500px-Grand_Theft_Auto_VI_logo_%28with_gradient%29.svg.png";

/// What the player is doing, as Discord shows it. `coop` = (invite, players now) when hosting.
pub fn activity(port: &str, what: &str, started: i64, coop: Option<(&str, u32)>) -> Value {
    let mut a = json!({
        // The Discord application is named after the game, so the card reads
        // "Grand Theft Auto VI", then the mode, then "en Ocaso"; the port is in the logo's tooltip.
        "details": what,
        "state": "en Ocaso",
        "timestamps": { "start": started },
        "assets": { "large_image": LOGO, "large_text": format!("Grand Theft Auto VI en {port}") },
    });
    match coop {
        Some((invite, n)) if !invite.trim().is_empty() => {
            use sha2::{Digest, Sha256};
            let id: String = Sha256::digest(invite.as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect();
            a["party"] = json!({ "id": id, "size": [n.clamp(1, 2), 2] });
            a["secrets"] = json!({ "join": invite.trim() });
        }
        _ => a["buttons"] = download_button(),
    }
    a
}

/// Discord shows buttons to others only, and never together with a join secret.
fn download_button() -> Value {
    json!([{ "label": "Descargar Ocaso", "url": REPO_URL }])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activity_hides_the_invite_unless_hosting() {
        let a = activity("LarpCity 1.3", "Historia", 1, None);
        assert!(a.get("secrets").is_none() && a.get("buttons").is_some());
        let b = activity("LarpCity 1.3", "Co-op", 1, Some(("1.2.3.4:27960 | abcd", 1)));
        assert_eq!(b["party"]["size"], json!([1, 2]));
        assert!(b.get("buttons").is_none(), "Discord refuses buttons together with secrets");
    }

    #[test]
    #[ignore = "needs Discord open"]
    fn real_presence() {
        let d = Discord::start(DiscordConfig { enabled: true, app_id: String::new(), allow_join: false }, |_| {});
        d.set(Some(activity("LarpCity 1.3", "Probando Ocaso", chrono::Local::now().timestamp(), None)));
        let secs: u64 = std::env::var("OCASO_DISCORD_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(8);
        std::thread::sleep(Duration::from_secs(secs));
        println!("estado: {}", d.state.lock().unwrap());
    }
}
