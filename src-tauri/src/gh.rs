//! GitHub's REST API, read without an account: 60 requests an hour per internet connection,
//! shared by everything on it. Every answer is kept on disk with its ETag. A repeat within ten
//! minutes is served from disk; a later one asks "changed since?", and a 304 answer does not
//! count against the limit. When GitHub refuses (limit spent, no network), the last good answer
//! is used, so a spent limit never stops Ocaso from showing what it already knew.

use crate::util::err;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const FRESH: Duration = Duration::from_secs(10 * 60);

/// Why a request gave nothing: the HTTP status (0 when there was no answer) and a sentence.
#[derive(Debug)]
pub struct Refused {
    pub status: u16,
    pub msg: String,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    etag: String,
    body: String,
}

fn cache_file(url: &str) -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    let key: String = Sha256::digest(url.as_bytes()).iter().take(12).map(|b| format!("{b:02x}")).collect();
    Some(PathBuf::from(base).join("es.ocaso.launcher").join("github").join(format!("{key}.json")))
}

fn save(file: &Option<PathBuf>, entry: &Entry) {
    if let Some(f) = file {
        if let Some(dir) = f.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if let Ok(b) = serde_json::to_vec(entry) {
            let _ = fs::write(f, b);
        }
    }
}

/// The sentence for a spent limit: when it comes back, from GitHub's own reset time.
pub fn limit_message(reset_epoch: Option<u64>) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    match reset_epoch.filter(|r| *r > now) {
        Some(r) => format!(
            "GitHub deja 60 consultas por hora sin cuenta y desde tu conexión ya se han gastado: vuelve a probar en {} min",
            (r - now).div_ceil(60)
        ),
        None => "GitHub deja 60 consultas por hora sin cuenta y desde tu conexión ya se han gastado: vuelve a probar en un rato".into(),
    }
}

/// GET an api.github.com URL, with the disk cache above.
pub fn get(url: &str) -> Result<String, Refused> {
    let file = cache_file(url);
    let cached: Option<Entry> = file.as_ref().and_then(|f| fs::read(f).ok()).and_then(|b| serde_json::from_slice(&b).ok());
    let age = file.as_ref().and_then(|f| fs::metadata(f).ok()).and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok());
    if let (Some(c), Some(a)) = (&cached, age) {
        if a < FRESH {
            return Ok(c.body.clone());
        }
    }
    let client = reqwest::blocking::Client::builder()
        .user_agent(concat!("Ocaso/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| Refused { status: 0, msg: err("preparar la conexión")(e) })?;
    let mut req = client.get(url).header("Accept", "application/vnd.github+json");
    if let Some(c) = cached.as_ref().filter(|c| !c.etag.is_empty()) {
        req = req.header("If-None-Match", &c.etag);
    }
    let resp = match req.send() {
        Ok(r) => r,
        Err(e) => {
            return cached.map(|c| c.body).ok_or(Refused { status: 0, msg: format!("no se pudo conectar con GitHub ({e})") });
        }
    };
    let status = resp.status().as_u16();
    if status == 304 {
        if let Some(c) = cached {
            save(&file, &c); // a fresh date: the next ten minutes come from disk
            return Ok(c.body);
        }
    }
    if resp.status().is_success() {
        let etag = resp.headers().get("etag").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        let body = resp.text().map_err(|e| Refused { status, msg: err("leer la respuesta de GitHub")(e) })?;
        save(&file, &Entry { etag, body: body.clone() });
        return Ok(body);
    }
    let spent = resp.headers().get("x-ratelimit-remaining").and_then(|v| v.to_str().ok()) == Some("0");
    let reset = resp.headers().get("x-ratelimit-reset").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok());
    if let Some(c) = cached {
        return Ok(c.body);
    }
    if (status == 403 || status == 429) && spent {
        return Err(Refused { status, msg: limit_message(reset) });
    }
    Err(Refused { status, msg: format!("GitHub respondió con un error (HTTP {status})") })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limit_sentence_says_when() {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        assert!(limit_message(Some(now + 600)).ends_with("en 10 min"), "{}", limit_message(Some(now + 600)));
        assert!(limit_message(None).ends_with("en un rato"));
        assert!(limit_message(Some(now - 5)).ends_with("en un rato"));
    }
}
