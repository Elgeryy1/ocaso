//! The Xbox app's sign-in, for writing to the game's cloud saves.
//!
//! Xbox refuses writes to Connected Storage signed with Ocaso's own sign-in (HTTP 403, for every
//! Microsoft client tried). Signed by the Xbox app on Windows they go through. So for uploads Ocaso
//! starts a small PowerShell script (xbox_app.ps1) inside the Xbox app's package
//! (`Invoke-CommandInDesktopPackage`), which signs each request with the account the Xbox app has open
//! on this PC and sends it. Ocaso talks to it over a named pipe only this user can open, one JSON line
//! per request; no password or token ever reaches Ocaso. The script only signs requests to GTA VI's
//! cloud saves of that account.
//!
//! The way of doing it comes from "GTA 6 Save to Anything" (github.com/Noamb15/gta6-save-to-anything,
//! MIT): see the script's header.

#[cfg(not(windows))]
use crate::util::Res;
use std::collections::BTreeMap;

/// What the cloud answered, through the Xbox app.
pub struct Reply {
    pub status: u16,
    /// Lower-case names: etag, retry-after, content-type ...
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

#[cfg(windows)]
pub use imp::Broker;

#[cfg(windows)]
mod imp {
    use super::Reply;
    use crate::util::Res;
    use base64::Engine;
    use serde_json::{json, Value};
    use std::io::{BufRead, BufReader, Write};
    use std::os::windows::process::CommandExt;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    const SCRIPT: &str = include_str!("xbox_app.ps1");
    const XBOX_APP: &str = "Microsoft.GamingApp_8wekyb3d8bbwe";
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    /// The script running inside the Xbox app, signed in as `gamertag`.
    pub struct Broker {
        reader: BufReader<std::fs::File>,
        writer: std::fs::File,
        dir: PathBuf,
        pub xuid: String,
        pub gamertag: String,
    }

    fn powershell() -> PathBuf {
        let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("C:\\Windows"));
        root.join("System32").join("WindowsPowerShell").join("v1.0").join("powershell.exe")
    }

    fn random_hex() -> String {
        let mut b = [0u8; 16];
        p256::elliptic_curve::rand_core::RngCore::fill_bytes(&mut p256::elliptic_curve::rand_core::OsRng, &mut b);
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    impl Broker {
        /// Starts the script in the Xbox app and waits for it to say who is signed in.
        pub fn start() -> Res<Broker> {
            let id = random_hex();
            let pipe = format!("Ocaso-xbox-{id}");
            let dir = std::env::temp_dir().join(format!("ocaso-xbox-{}", &id[..12]));
            std::fs::create_dir_all(&dir).map_err(|e| format!("preparar el inicio de sesión de la app Xbox: {e}"))?;
            let script = dir.join("ocaso-xbox.ps1");
            if let Err(e) = std::fs::write(&script, SCRIPT) {
                let _ = std::fs::remove_dir_all(&dir);
                return Err(format!("preparar el inicio de sesión de la app Xbox: {e}"));
            }
            let ps = powershell();
            let (s, p) = (script.to_string_lossy().to_string(), ps.to_string_lossy().to_string());
            if s.contains(['\'', '"']) || p.contains(['\'', '"']) {
                let _ = std::fs::remove_dir_all(&dir);
                return Err("la carpeta temporal de Windows tiene comillas en su ruta y la app Xbox no puede usarla".into());
            }
            let args = format!("-NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -File \"{s}\" -PipeName {pipe}");
            let cmd = format!("Invoke-CommandInDesktopPackage -PackageFamilyName '{XBOX_APP}' -AppId 'Microsoft.Xbox.App' -Command '{p}' -Args '{args}' -PreventBreakaway -ErrorAction Stop");
            let out = std::process::Command::new(&ps)
                .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &cmd])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
            match out {
                Ok(o) if o.status.success() => {}
                Ok(o) => {
                    let _ = std::fs::remove_dir_all(&dir);
                    let err = String::from_utf8_lossy(&o.stderr);
                    let first: String = err.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim().chars().take(200).collect();
                    return Err(format!("No se pudo usar la app Xbox de este PC ({first}). Instálala o actualízala, junto con Gaming Services, desde la Microsoft Store."));
                }
                Err(e) => {
                    let _ = std::fs::remove_dir_all(&dir);
                    return Err(format!("No se pudo abrir PowerShell para usar la app Xbox ({e})."));
                }
            }
            let path = format!(r"\\.\pipe\{pipe}");
            let started = Instant::now();
            let file = loop {
                match std::fs::OpenOptions::new().read(true).write(true).open(&path) {
                    Ok(f) => break f,
                    Err(_) if started.elapsed() < Duration::from_secs(45) => std::thread::sleep(Duration::from_millis(250)),
                    Err(_) => {
                        let _ = std::fs::remove_dir_all(&dir);
                        return Err("La app Xbox no respondió en 45 segundos. Si este PC no deja usar PowerShell (de trabajo o de clase), aquí no se puede; si no, actualiza la app Xbox y vuelve a probar.".into());
                    }
                }
            };
            let writer = match file.try_clone() {
                Ok(w) => w,
                Err(e) => {
                    let _ = std::fs::remove_dir_all(&dir);
                    return Err(format!("hablar con la app Xbox: {e}"));
                }
            };
            let mut b = Broker { reader: BufReader::new(file), writer, dir, xuid: String::new(), gamertag: String::new() };
            let hello = b.read_line().map_err(|e| format!("La app Xbox dejó de responder ({e})."))?;
            if hello["ok"].as_bool() != Some(true) {
                let detail = hello["detail"].as_str().unwrap_or_default().to_string();
                return Err(match hello["reason"].as_str().unwrap_or_default() {
                    "not_signed_in" if detail.contains("0x89245106") || detail.contains("not signed in") => {
                        "La app Xbox de este PC no tiene ninguna cuenta iniciada. Ábrela, entra con la cuenta a la que quieres subir la partida y vuelve a mirar.".to_string()
                    }
                    "not_signed_in" => format!("La app Xbox no pudo dar su cuenta ({detail}). Ábrela, comprueba que tiene iniciada la cuenta a la que quieres subir y vuelve a mirar."),
                    "xbox_live" => format!("Xbox Live no aceptó la cuenta de la app Xbox ({detail}). Ábrela, comprueba que está conectada y vuelve a mirar."),
                    _ => format!("No se pudo usar el inicio de sesión de la app Xbox ({detail}). Actualiza la app Xbox y Gaming Services desde la Microsoft Store."),
                });
            }
            b.xuid = hello["xuid"].as_str().unwrap_or_default().to_string();
            b.gamertag = hello["gamertag"].as_str().unwrap_or_default().to_string();
            if b.xuid.is_empty() || !b.xuid.bytes().all(|c| c.is_ascii_digit()) {
                return Err("La app Xbox no dio ninguna cuenta.".into());
            }
            Ok(b)
        }

        fn read_line(&mut self) -> Result<Value, String> {
            let mut line = String::new();
            match self.reader.read_line(&mut line) {
                Ok(0) => Err("se cerró".into()),
                Ok(_) => serde_json::from_str(line.trim()).map_err(|_| "dio una respuesta que no se entiende".to_string()),
                Err(e) => Err(e.to_string()),
            }
        }

        /// One request, signed by the Xbox app. Err when it got no answer from the cloud.
        pub fn send(&mut self, method: &str, url: &str, headers: &[(String, String)], body: &[u8]) -> Result<Reply, String> {
            let hs: serde_json::Map<String, Value> = headers.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect();
            let b64 = base64::engine::general_purpose::STANDARD;
            let mut line = json!({ "method": method, "url": url, "headers": hs, "body": b64.encode(body) }).to_string();
            line.push('\n');
            self.writer.write_all(line.as_bytes()).map_err(|e| format!("la app Xbox dejó de responder ({e})"))?;
            self.writer.flush().map_err(|e| format!("la app Xbox dejó de responder ({e})"))?;
            let a = self.read_line().map_err(|e| format!("la app Xbox dejó de responder ({e})"))?;
            if let Some(e) = a["error"].as_str() {
                return Err(format!("la app Xbox: {e}"));
            }
            let status = a["status"].as_u64().ok_or("la app Xbox dio una respuesta sin estado")? as u16;
            let headers = a["headers"].as_object().map(|m| m.iter().map(|(k, v)| (k.to_ascii_lowercase(), v.as_str().unwrap_or_default().to_string())).collect()).unwrap_or_default();
            let body = b64.decode(a["body"].as_str().unwrap_or_default()).map_err(|_| "la app Xbox dio una respuesta que no se entiende")?;
            Ok(Reply { status, headers, body })
        }
    }

    impl Drop for Broker {
        fn drop(&mut self) {
            let _ = self.writer.write_all(b"{\"close\":true}\n");
            let _ = self.writer.flush();
            let mut line = String::new();
            let _ = self.reader.read_line(&mut line);
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

#[cfg(not(windows))]
pub struct Broker {
    pub xuid: String,
    pub gamertag: String,
}

#[cfg(not(windows))]
impl Broker {
    pub fn start() -> Res<Broker> {
        Err("subir a Xbox necesita la app Xbox de Windows".into())
    }
    pub fn send(&mut self, _: &str, _: &str, _: &[(String, String)], _: &[u8]) -> Result<Reply, String> {
        Err("subir a Xbox necesita la app Xbox de Windows".into())
    }
}
