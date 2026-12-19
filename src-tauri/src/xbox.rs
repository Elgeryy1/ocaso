//! The game's Xbox cloud saves, downloaded by Ocaso itself.
//!
//! The way it works was documented by xbox-cloud-save-downloader (github.com/ardax12, MIT):
//! 1. Microsoft sign-in with a device code: the player opens microsoft.com/link, types the code
//!    and signs in there. Ocaso never sees the password.
//! 2. That Microsoft token becomes Xbox Live tokens (device, user, XSTS). These requests carry a
//!    proof-of-possession signature made with a P-256 key kept on this PC.
//! 3. Title Hub gives the game's storage id (SCID) and package name; Connected Storage lists the
//!    save containers and each one's parts, which are downloaded with GET only.
//! 4. Beta: `upload` replaces one story slot that already exists in the cloud (see below), with
//!    the lock held and a verified copy of that slot taken first as the way back; `undo` puts the
//!    copy back while the slot still has what the upload left. Xbox refuses writes signed with the
//!    sign-in above (HTTP 403), so uploads, undo and the slot list go through the Xbox app's own
//!    sign-in instead (xbox_app.rs): the account the Xbox app has open on this PC.
//!
//! The result is a folder per container holding "Save Game Data" and "Save Game Header", which
//! transfer.rs already reads like any other source.

use crate::util::{err, Res};
use base64::Engine;
use p256::ecdsa::{signature::Signer, Signature, SigningKey};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

const CLIENT_ID: &str = "0000000048183522";
const SCOPE: &str = "service::user.auth.xboxlive.com::MBI_SSL";
const CONNECT_URL: &str = "https://login.live.com/oauth20_connect.srf";
const TOKEN_URL: &str = "https://login.live.com/oauth20_token.srf";
const DEVICE_URL: &str = "https://device.auth.xboxlive.com/device/authenticate";
const USER_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XSTS_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const STORAGE: &str = "https://titlestorage.xboxlive.com/connectedstorage";
/// The game's storage id: Title Hub lists the Xbox Series game with it (its title id there is
/// another one), and storage only answers when the package name comes along.
const SCID: &str = "00000000-0000-0000-0000-00007952987a";
const FALLBACK_PFN: &str = "RockstarGamesInc.28872443D20A7_k2ss7vbb13xte";

#[derive(Serialize, Deserialize, Default, Clone)]
struct Session {
    /// The P-256 key the Xbox tokens are bound to, hex.
    key: String,
    refresh_token: String,
    gamertag: String,
}

fn session_path(dir: &Path) -> PathBuf {
    dir.join("xbox").join("sesion.json")
}

fn load(dir: &Path) -> Option<Session> {
    serde_json::from_str(&std::fs::read_to_string(session_path(dir)).ok()?).ok()
}

fn save(dir: &Path, s: &Session) -> Res<()> {
    let p = session_path(dir);
    std::fs::create_dir_all(p.parent().unwrap()).map_err(err("guardar la sesión de Xbox"))?;
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec(s).unwrap()).map_err(err("guardar la sesión de Xbox"))?;
    std::fs::rename(&tmp, &p).map_err(err("guardar la sesión de Xbox"))
}

#[derive(Serialize, Clone)]
pub struct XboxStatus {
    pub signed_in: bool,
    pub gamertag: String,
}

pub fn status(dir: &Path) -> XboxStatus {
    match load(dir) {
        Some(s) => XboxStatus { signed_in: true, gamertag: s.gamertag },
        None => XboxStatus { signed_in: false, gamertag: String::new() },
    }
}

pub fn logout(dir: &Path) -> Res<()> {
    LOGIN.fetch_add(1, Ordering::SeqCst);
    let p = session_path(dir);
    if p.exists() {
        std::fs::remove_file(p).map_err(err("cerrar la sesión de Xbox"))?;
    }
    Ok(())
}

fn http() -> Res<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(60))
        .user_agent(concat!("Ocaso/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(err("preparar la conexión"))
}

// ---------- Microsoft sign-in ----------

#[derive(Serialize, Clone)]
pub struct DeviceCode {
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
}

/// Each sign-in attempt; starting another or signing out stops the one waiting.
static LOGIN: AtomicU64 = AtomicU64::new(0);

/// Starts the device-code sign-in. `done` is called from a background thread with the gamertag,
/// or the reason it failed.
pub fn login_start(dir: &Path, done: impl Fn(Result<String, String>) + Send + 'static) -> Res<DeviceCode> {
    let c = http()?;
    let r: Value = c
        .post(CONNECT_URL)
        .form(&[("client_id", CLIENT_ID), ("scope", SCOPE), ("response_type", "device_code")])
        .send()
        .map_err(err("conectar con Microsoft"))?
        .json()
        .map_err(err("leer la respuesta de Microsoft"))?;
    let device_code = r["device_code"].as_str().ok_or_else(|| format!("Microsoft no dio un código: {}", r["error_description"].as_str().unwrap_or("")))?.to_string();
    let code = DeviceCode {
        user_code: r["user_code"].as_str().unwrap_or_default().to_string(),
        verification_uri: r["verification_uri"].as_str().unwrap_or("https://www.microsoft.com/link").to_string(),
        expires_in: r["expires_in"].as_u64().unwrap_or(900),
    };
    let mut interval = r["interval"].as_u64().unwrap_or(5).max(1);
    let me = LOGIN.fetch_add(1, Ordering::SeqCst) + 1;
    let dir = dir.to_path_buf();
    let expires = code.expires_in;
    std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(expires);
        let res = (|| -> Res<String> {
            loop {
                std::thread::sleep(Duration::from_secs(interval));
                if LOGIN.load(Ordering::SeqCst) != me {
                    return Err(String::new());
                }
                if Instant::now() > deadline {
                    return Err("el código caducó: vuelve a empezar".into());
                }
                let resp = c
                    .post(TOKEN_URL)
                    .form(&[("client_id", CLIENT_ID), ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"), ("device_code", device_code.as_str())])
                    .send()
                    .map_err(err("conectar con Microsoft"))?;
                let ok = resp.status().is_success();
                let v: Value = resp.json().unwrap_or(Value::Null);
                if ok {
                    let refresh = v["refresh_token"].as_str().ok_or("Microsoft no dio una sesión que se pueda guardar")?.to_string();
                    let access = v["access_token"].as_str().ok_or("Microsoft no dio un acceso")?.to_string();
                    let key = SigningKey::random(&mut p256::elliptic_curve::rand_core::OsRng);
                    let x = xsts(&c, &key, &access)?;
                    let s = Session { key: hex(&key.to_bytes()), refresh_token: refresh, gamertag: x.gamertag.clone() };
                    save(&dir, &s)?;
                    return Ok(x.gamertag);
                }
                match v["error"].as_str().unwrap_or("") {
                    "authorization_pending" => continue,
                    "slow_down" => interval += 5,
                    "expired_token" => return Err("el código caducó: vuelve a empezar".into()),
                    "access_denied" | "declined" => return Err("has rechazado el permiso en la página de Microsoft".into()),
                    e => return Err(format!("Microsoft no aceptó el inicio de sesión ({e})")),
                }
            }
        })();
        if !matches!(&res, Err(e) if e.is_empty()) {
            done(res);
        }
    });
    Ok(code)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

// ---------- Xbox Live tokens ----------

fn b64url(b: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

/// Windows FILETIME now: 100 ns ticks since 1601.
fn filetime() -> u64 {
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    (unix + 11_644_473_600) * 10_000_000
}

/// The proof-of-possession "Signature" header.
pub fn sign(key: &SigningKey, method: &str, url: &str, auth: &str, body: &[u8], ts: u64) -> String {
    let u: reqwest::Url = url.parse().expect("url");
    let mut path = u.path().to_string();
    if let Some(q) = u.query() {
        path = format!("{path}?{q}");
    }
    let mut payload = vec![];
    payload.extend_from_slice(&1u32.to_be_bytes());
    payload.push(0);
    payload.extend_from_slice(&ts.to_be_bytes());
    payload.push(0);
    for part in [method.as_bytes(), path.as_bytes(), auth.as_bytes(), body] {
        payload.extend_from_slice(part);
        payload.push(0);
    }
    let sig: Signature = key.sign(&payload);
    let mut out = vec![];
    out.extend_from_slice(&1u32.to_be_bytes());
    out.extend_from_slice(&ts.to_be_bytes());
    out.extend_from_slice(&sig.to_bytes());
    base64::engine::general_purpose::STANDARD.encode(out)
}

fn proof_key(key: &SigningKey) -> Value {
    let p = key.verifying_key().to_encoded_point(false);
    json!({ "crv": "P-256", "alg": "ES256", "use": "sig", "kty": "EC", "x": b64url(p.x().unwrap()), "y": b64url(p.y().unwrap()) })
}

fn xbl_post(c: &reqwest::blocking::Client, key: &SigningKey, url: &str, body: Value) -> Res<Value> {
    let bytes = serde_json::to_vec(&body).unwrap();
    let resp = c
        .post(url)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .header("x-xbl-contract-version", "1")
        .header("Signature", sign(key, "POST", url, "", &bytes, filetime()))
        .body(bytes)
        .send()
        .map_err(err("conectar con Xbox"))?;
    let status = resp.status();
    let xerr = resp.headers().get("x-err").and_then(|v| v.to_str().ok()).map(|s| s.to_string());
    let v: Value = resp.json().unwrap_or(Value::Null);
    if !status.is_success() {
        let code = v["XErr"].as_u64().map(|n| n.to_string()).or(xerr).unwrap_or_default();
        return Err(match code.as_str() {
            "2148916233" => "esa cuenta de Microsoft no tiene perfil de Xbox".into(),
            "2148916235" => "Xbox no está disponible para esa cuenta".into(),
            "2148916236" | "2148916237" => "la cuenta necesita verificar la edad en xbox.com".into(),
            "2148916238" => "es una cuenta infantil: necesita el permiso de un adulto en Family Safety".into(),
            _ => format!("Xbox respondió {status}{}", if code.is_empty() { String::new() } else { format!(" ({code})") }),
        });
    }
    Ok(v)
}

struct Xsts {
    auth: String,
    xuid: String,
    gamertag: String,
}

fn xsts(c: &reqwest::blocking::Client, key: &SigningKey, msa_access: &str) -> Res<Xsts> {
    let rnd = || {
        let mut b = [0u8; 16];
        p256::elliptic_curve::rand_core::RngCore::fill_bytes(&mut p256::elliptic_curve::rand_core::OsRng, &mut b);
        b[6] = (b[6] & 0x0f) | 0x40;
        b[8] = (b[8] & 0x3f) | 0x80;
        let h = hex(&b);
        format!("{{{}-{}-{}-{}-{}}}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
    };
    let device = xbl_post(c, key, DEVICE_URL, json!({
        "RelyingParty": "http://auth.xboxlive.com", "TokenType": "JWT",
        "Properties": { "AuthMethod": "ProofOfPossession", "Id": rnd(), "DeviceType": "Win32", "SerialNumber": rnd(), "Version": "0.0.0", "ProofKey": proof_key(key) }
    }))?;
    let user = xbl_post(c, key, USER_URL, json!({
        "RelyingParty": "http://auth.xboxlive.com", "TokenType": "JWT",
        "Properties": { "AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": format!("t={msa_access}") }
    }))?;
    let x = xbl_post(c, key, XSTS_URL, json!({
        "RelyingParty": "http://xboxlive.com", "TokenType": "JWT",
        "Properties": { "SandboxId": "RETAIL", "UserTokens": [user["Token"]], "DeviceToken": device["Token"] }
    }))?;
    let claims = &x["DisplayClaims"]["xui"][0];
    let uhs = claims["uhs"].as_str().ok_or("Xbox no dio el usuario")?;
    Ok(Xsts {
        auth: format!("XBL3.0 x={uhs};{}", x["Token"].as_str().ok_or("Xbox no dio un acceso")?),
        xuid: claims["xid"].as_str().unwrap_or_default().to_string(),
        gamertag: claims["gtg"].as_str().or(claims["mgt"].as_str()).unwrap_or_default().to_string(),
    })
}

/// A fresh XSTS from the saved session (the Microsoft refresh token is renewed and kept).
fn signed_in(c: &reqwest::blocking::Client, dir: &Path) -> Res<Xsts> {
    signed_in_with_key(c, dir).map(|(x, _)| x)
}

/// The same, with the key the tokens are bound to (writes carry its signature).
fn signed_in_with_key(c: &reqwest::blocking::Client, dir: &Path) -> Res<(Xsts, SigningKey)> {
    let mut s = load(dir).ok_or("inicia sesión con tu cuenta de Xbox")?;
    let key = SigningKey::from_slice(&unhex(&s.key).ok_or("sesión de Xbox dañada: vuelve a iniciar sesión")?).map_err(|_| "sesión de Xbox dañada: vuelve a iniciar sesión".to_string())?;
    let resp = c
        .post(TOKEN_URL)
        .form(&[("client_id", CLIENT_ID), ("grant_type", "refresh_token"), ("refresh_token", s.refresh_token.as_str()), ("scope", SCOPE)])
        .send()
        .map_err(err("conectar con Microsoft"))?;
    let ok = resp.status().is_success();
    let v: Value = resp.json().unwrap_or(Value::Null);
    if !ok {
        let _ = logout(dir);
        return Err("la sesión de Xbox ha caducado: vuelve a iniciar sesión".into());
    }
    if let Some(r) = v["refresh_token"].as_str() {
        s.refresh_token = r.to_string();
    }
    let x = xsts(c, &key, v["access_token"].as_str().ok_or("Microsoft no dio un acceso")?)?;
    if !x.gamertag.is_empty() {
        s.gamertag = x.gamertag.clone();
    }
    save(dir, &s)?;
    Ok((x, key))
}

// ---------- the cloud saves ----------

fn get(c: &reqwest::blocking::Client, x: &Xsts, url: &str, contract: &str, pfn: Option<&str>) -> Res<reqwest::blocking::Response> {
    let mut rq = c.get(url).header("Authorization", &x.auth).header("x-xbl-contract-version", contract).header("Accept", "application/json, */*").header("Accept-Language", "es-ES");
    if let Some(p) = pfn {
        rq = rq.header("x-xbl-pfn", p);
    }
    for attempt in 0..4 {
        let r = rq.try_clone().unwrap().send().map_err(err("conectar con Xbox"))?;
        if r.status().as_u16() == 429 && attempt < 3 {
            std::thread::sleep(Duration::from_secs(2 << attempt));
            continue;
        }
        return Ok(r);
    }
    unreachable!()
}

fn enc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b",._-".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn safe_name(s: &str) -> String {
    let n: String = s.chars().map(|c| if c.is_alphanumeric() || " ._-~()".contains(c) { c } else { '_' }).collect();
    let n = n.trim().trim_matches('.').to_string();
    if n.is_empty() { "parte".into() } else { n }
}

/// Downloads every save container of the game into `out\<container>\<part>`. Returns how many.
pub fn download(dir: &Path, out: &Path, progress: impl Fn(u64, u64, &str)) -> Res<usize> {
    let c = http()?;
    progress(0, 0, "entrando en Xbox");
    let x = signed_in(&c, dir)?;
    progress(0, 0, "buscando el juego en tu Xbox");
    let hub: Value = get(&c, &x, &format!("https://titlehub.xboxlive.com/users/xuid({})/titles/titlehistory/decoration/scid,detail", x.xuid), "2", None)?.json().unwrap_or(Value::Null);
    let title = hub["titles"].as_array().and_then(|t| {
        t.iter().find(|t| t["serviceConfigId"].as_str().is_some_and(|s| s.eq_ignore_ascii_case(SCID)) && t["pfn"].as_str().is_some())
            .or_else(|| t.iter().find(|t| t["serviceConfigId"].as_str().is_some_and(|s| s.eq_ignore_ascii_case(SCID))))
    });
    let scid = SCID.to_string();
    let pfn = Some(title.and_then(|t| t["pfn"].as_str()).unwrap_or(FALLBACK_PFN).to_string());
    let base = format!("{STORAGE}/users/xuid({})/scids/{scid}", x.xuid);
    // The list comes in pages (maxItems, continuationToken).
    let mut blobs: Vec<String> = vec![];
    let mut token: Option<String> = None;
    let mut seen = HashSet::new();
    for page in 0..200 {
        let url = match &token {
            Some(t) => format!("{base}?maxItems=100&continuationToken={}", enc(t)),
            None => format!("{base}?maxItems=100"),
        };
        let list = get(&c, &x, &url, "107", pfn.as_deref())?;
        let status = list.status().as_u16();
        let v: Value = list.json().unwrap_or(Value::Null);
        if status == 404 && page == 0 {
            return Err(if title.is_none() { "esa cuenta no ha jugado al juego en Xbox".into() } else { "tu Xbox no tiene partidas del juego en la nube. En la consola, guarda, cierra el juego y espera un par de minutos".into() });
        }
        if status != 200 {
            return Err(format!("Xbox no dejó ver tus partidas (HTTP {status}{})", v["description"].as_str().map(|d| format!(": {d}")).unwrap_or_default()));
        }
        for name in v["blobs"].as_array().into_iter().flatten().filter_map(|b| b["fileName"].as_str()) {
            if !blobs.iter().any(|n| n == name) {
                blobs.push(name.to_string());
            }
        }
        match v["pagingInfo"]["continuationToken"].as_str().filter(|t| !t.is_empty() && seen.insert(t.to_string())) {
            Some(t) => token = Some(t.to_string()),
            None => break,
        }
    }
    if blobs.is_empty() {
        return Err("tu Xbox no tiene partidas del juego en la nube".into());
    }
    std::fs::create_dir_all(out).map_err(err("crear la carpeta de la descarga"))?;
    let total = blobs.len() as u64;
    let mut n = 0;
    for (i, name) in blobs.iter().enumerate() {
        progress(i as u64, total, "bajando partidas");
        let atoms: Value = get(&c, &x, &format!("{base}/{}", enc(name)), "107", pfn.as_deref())?.json().map_err(err("leer la lista de partes"))?;
        let Some(map) = atoms["atoms"].as_object() else { continue };
        let folder = out.join(safe_name(name.trim_end_matches(",savedgame")));
        std::fs::create_dir_all(&folder).map_err(err("crear la carpeta de la partida"))?;
        for (part, id) in map {
            let Some(id) = id.as_str() else { continue };
            let r = get(&c, &x, &format!("{base}/{}", enc(id)), "107", pfn.as_deref())?;
            if !r.status().is_success() {
                return Err(format!("no se pudo bajar «{name}» (HTTP {})", r.status()));
            }
            let bytes = r.bytes().map_err(err("bajar una partida"))?;
            let f = folder.join(safe_name(part));
            std::fs::write(f.with_extension("part"), &bytes).map_err(err("guardar una partida"))?;
            std::fs::rename(f.with_extension("part"), &f).map_err(err("guardar una partida"))?;
        }
        n += 1;
        std::thread::sleep(Duration::from_millis(200));
    }
    progress(total, total, "bajando partidas");
    Ok(n)
}

// ---------- uploading a save to the cloud (beta) ----------
//
// The reverse of `download`, as Xbox-Save-Transfer (github.com/LotteWS, GPL-3.0) and Save Garage
// found the service to work; written here from that description:
//   0. a lock an earlier run may still hold is given back first: its id is kept in
//      xbox\cerrojo.json from before the PUT until a DELETE is answered
//   1. PUT  {base}/lock?friendlyName=..   (x-xbl-lock-ver: 1, x-xbl-lock-ext: our own lock id);
//      409 (code 2019) is another device holding it: wait 30/30/60/60 s, cancellable
//   2. with the lock held, the slot is copied (raw manifest, ETag, parts), read again and checked
//   3. per part: POST {base}/atoms/{GUID} {"size": n} -> an Azure blob address; PUT the bytes there
//      in blocks; POST {base}/atoms/{GUID}?commit=true {"blockIds": [...], "size": n}
//   4. PUT  {base}/savedgames/{slot}?clientFileTime=..&displayName=..  with If-Match: the slot's
//      ETag, body {"atoms": [{"name": part, "atom": GUID}]}: the slot switches to the new parts
//      at once, and only if nobody changed it since Ocaso read it
//   5. read the slot back and compare every byte; DELETE {base}/lock?newSavesUploaded=..
// Only a story slot that already exists in the cloud is replaced (the game made it, Ocaso never
// invents one), only with a save that passes the game's own checks and says inside that it is
// that slot's. Every run is written to nube-xbox\subidas.jsonl (never a token), which is also what
// «deshacer la última subida» reads.

const DATA: &str = "Save Game Data";
const HEADER: &str = "Save Game Header";
/// A lock id kept on disk is forgotten after this long, whatever happened to it.
const LOCK_MEMORY: u64 = 7 * 24 * 3600;
/// Seconds between tries while another device holds the cloud's lock.
const LOCK_WAITS: [u64; 4] = [30, 30, 60, 60];
const BLOCK: usize = 4 * 1024 * 1024;

/// Set by «cancelar»: stops a wait for the lock, or a run before the slot is switched.
static CANCEL: AtomicBool = AtomicBool::new(false);

pub fn cancel() {
    CANCEL.store(true, Ordering::SeqCst);
}

fn lock_path(dir: &Path) -> PathBuf {
    dir.join("xbox").join("cerrojo.json")
}

fn records_dir(dir: &Path) -> PathBuf {
    dir.join("nube-xbox")
}

fn now_s() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn now_iso() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

fn sha256_hex(b: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex(&Sha256::digest(b))
}

/// The bare id of an atom ("…,binary" in manifests, bare when uploading), upper case.
fn atom_id(a: &str) -> String {
    a.split(',').next().unwrap_or(a).trim().to_uppercase()
}

fn same_atoms(a: &[(String, String)], b: &[(String, String)]) -> bool {
    let norm = |v: &[(String, String)]| {
        let mut x: Vec<(String, String)> = v.iter().map(|(n, id)| (n.to_lowercase(), atom_id(id))).collect();
        x.sort();
        x
    };
    norm(a) == norm(b)
}

/// "SARC0003" from "SARC0003,savedgame" (the suffix in any case).
fn slot_of(file_name: &str) -> Option<&str> {
    let n = file_name.len();
    (n > 10 && file_name.is_char_boundary(n - 10) && file_name[n - 10..].eq_ignore_ascii_case(",savedgame")).then(|| &file_name[..n - 10])
}

fn u32_le(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4).map(|s| u32::from_le_bytes(s.try_into().unwrap())).unwrap_or(0)
}

fn utf16z(b: &[u8]) -> String {
    let units: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|u| *u != 0).collect();
    String::from_utf16_lossy(&units)
}

/// One answer of the cloud, read whole.
struct Answer {
    status: u16,
    etag: Option<String>,
    retry_after: Option<u64>,
    body: Vec<u8>,
}

impl Answer {
    fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
    /// The service's own error code ("2019" is the lock held by another device).
    fn code(&self) -> String {
        let v = self.json();
        for k in ["code", "Code", "XErr", "errorCode", "error"] {
            let x = if v[k].is_object() { &v[k]["code"] } else { &v[k] };
            if let Some(s) = x.as_str() {
                return s.to_string();
            }
            if let Some(n) = x.as_u64() {
                return n.to_string();
            }
        }
        String::new()
    }
    fn description(&self) -> String {
        let v = self.json();
        ["description", "Description", "message", "Message"].iter().find_map(|k| v[*k].as_str()).unwrap_or_default().chars().take(200).collect()
    }
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body[..self.body.len().min(4000)]).to_lowercase()
    }
    fn locked(&self) -> bool {
        self.status == 409 && (self.code() == "2019" || self.text().contains("locked by another"))
    }
}

fn locked_msg(what: &str) -> String {
    format!("la nube está bloqueada por otro dispositivo ({what}): el juego sigue abierto en la Xbox o en Quick Resume. Sal del juego del todo y vuelve a intentarlo")
}

/// What an answer that isn't a yes means, for the player. Whether the cloud changed is said by
/// whoever calls (see `finish`).
fn fail(a: &Answer, what: &str) -> String {
    let s = a.status;
    let t = a.text();
    if a.locked() {
        return locked_msg(what);
    }
    if s == 507 || t.contains("quota") || t.contains("insufficient storage") {
        return format!("no cabe en tu nube de Xbox ({what}, HTTP {s}): la cuenta no tiene sitio para este juego. Borra partidas viejas desde la Xbox");
    }
    match s {
        401 | 403 => format!("Xbox no deja a Ocaso escribir en tu nube ({what}, HTTP {s})"),
        404 => format!("Xbox no encuentra lo que se pidió ({what}, HTTP 404)"),
        409 | 412 => format!("la partida cambió en la nube mientras tanto ({what}, HTTP {s})"),
        429 | 500..=599 => format!("Xbox tiene problemas ahora mismo ({what}, HTTP {s}): prueba dentro de un rato"),
        _ => format!("Xbox respondió {s} al {what}{}", Some(a.description()).filter(|d| !d.is_empty()).map(|d| format!(": {d}")).unwrap_or_default()),
    }
}

/// A lock id this PC may still hold in the cloud, kept per account.
#[derive(Serialize, Deserialize, Clone)]
struct HeldLock {
    ext: String,
    since: u64,
    uploaded: bool,
}

/// A slot's parts (name -> atom id) as the cloud lists them, its version tag and the raw answer.
struct Manifest {
    parts: Vec<(String, String)>,
    etag: Option<String>,
    raw: Vec<u8>,
}

fn parse_atoms(v: &Value) -> Option<Vec<(String, String)>> {
    let raw = if v.get("atoms").is_some() { &v["atoms"] } else { &v["Atoms"] };
    let mut out = vec![];
    if let Some(m) = raw.as_object() {
        for (k, a) in m {
            out.push((k.clone(), a.as_str()?.to_string()));
        }
    } else if let Some(arr) = raw.as_array() {
        for it in arr {
            let n = it["name"].as_str().or(it["Name"].as_str())?;
            let a = it["atom"].as_str().or(it["Atom"].as_str())?;
            out.push((n.to_string(), a.to_string()));
        }
    } else {
        return None;
    }
    out.sort();
    Some(out)
}

/// The title's storage, signed in, for writing.
struct Cloud {
    c: reqwest::blocking::Client,
    x: Xsts,
    key: SigningKey,
    base: String,
    pfn: String,
    lock: Option<String>,
    lock_file: PathBuf,
    /// The Xbox app signs the requests (every real upload). None: Ocaso's own token (the tests).
    app: Option<RefCell<crate::xbox_app::Broker>>,
    /// Tests: upload addresses must start with this instead of being Azure's.
    blob_prefix: Option<String>,
    block: usize,
    lock_waits: Vec<u64>,
    /// Milliseconds per second of waiting (the tests shrink every wait).
    ms_per_s: u64,
    cancel: &'static AtomicBool,
    /// Each request's step and answer, for the record (never headers or tokens).
    log: RefCell<Vec<String>>,
}

fn guid() -> String {
    let mut b = [0u8; 16];
    p256::elliptic_curve::rand_core::RngCore::fill_bytes(&mut p256::elliptic_curve::rand_core::OsRng, &mut b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h = hex(&b).to_uppercase();
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

impl Cloud {
    /// The cloud of the account the Xbox app has open on this PC, signed by the Xbox app.
    fn open(dir: &Path) -> Res<Cloud> {
        let c = http()?;
        let app = crate::xbox_app::Broker::start()?;
        let x = Xsts { auth: String::new(), xuid: app.xuid.clone(), gamertag: app.gamertag.clone() };
        let base = format!("{STORAGE}/users/xuid({})/scids/{SCID}", x.xuid);
        Ok(Cloud {
            c,
            x,
            // unused: the Xbox app signs
            key: SigningKey::random(&mut p256::elliptic_curve::rand_core::OsRng),
            base,
            pfn: FALLBACK_PFN.to_string(),
            lock: None,
            lock_file: lock_path(dir),
            app: Some(RefCell::new(app)),
            blob_prefix: None,
            block: BLOCK,
            lock_waits: LOCK_WAITS.to_vec(),
            ms_per_s: 1000,
            cancel: &CANCEL,
            log: RefCell::new(vec![]),
        })
    }

    fn note(&self, s: String) {
        self.log.borrow_mut().push(s);
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    /// Waits `secs` seconds; true when «cancelar» cut it short.
    fn pause(&self, secs: u64) -> bool {
        let end = Instant::now() + Duration::from_millis(secs * self.ms_per_s);
        loop {
            if self.cancelled() {
                return true;
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            std::thread::sleep(left.min(Duration::from_millis(100)));
        }
    }

    /// One signed request to the title's storage. `suffix` goes after the base address. Reads are
    /// asked again when no answer comes or the service is busy; writes only when it said 429.
    fn call(&self, method: &str, suffix: &str, body: Option<&Value>, extra: &[(&str, &str)], stage: &str) -> Res<Answer> {
        let url = format!("{}{suffix}", self.base);
        let bytes = body.map(|b| serde_json::to_vec(b).unwrap()).unwrap_or_default();
        let m = reqwest::Method::from_bytes(method.as_bytes()).map_err(err("preparar la petición"))?;
        let read = method == "GET";
        let mut attempt = 0u32;
        loop {
            if let Some(app) = &self.app {
                let mut hs: Vec<(String, String)> = vec![
                    ("x-xbl-contract-version".into(), "107".into()),
                    ("x-xbl-pfn".into(), self.pfn.clone()),
                    ("Accept".into(), "application/json, */*".into()),
                    ("Accept-Language".into(), "es-ES".into()),
                    ("MS-CV".into(), format!("{}.0", &guid().replace('-', "")[..16])),
                ];
                if let Some(l) = &self.lock {
                    hs.push(("x-xbl-lock-ext".into(), l.clone()));
                }
                if body.is_some() {
                    hs.push(("Content-Type".into(), "application/json".into()));
                }
                hs.extend(extra.iter().map(|(k, v)| (k.to_string(), v.to_string())));
                let sent = app.borrow_mut().send(method, &url, &hs, &bytes);
                let answer = sent.map(|r| Answer {
                    status: r.status,
                    etag: r.headers.get("etag").cloned(),
                    retry_after: r.headers.get("retry-after").and_then(|s| s.trim().parse::<u64>().ok()),
                    body: r.body,
                });
                match self.settle(answer, read, stage, &mut attempt) {
                    Some(r) => return r,
                    None => continue,
                }
            }
            let mut rq = self
                .c
                .request(m.clone(), &url)
                .header("Authorization", &self.x.auth)
                .header("x-xbl-contract-version", "107")
                .header("x-xbl-pfn", &self.pfn)
                .header("Accept", "application/json, */*")
                .header("Accept-Language", "es-ES")
                .header("MS-CV", format!("{}.0", &guid().replace('-', "")[..16]))
                .header("Signature", sign(&self.key, method, &url, &self.x.auth, &bytes, filetime()));
            if let Some(l) = &self.lock {
                rq = rq.header("x-xbl-lock-ext", l);
            }
            if body.is_some() {
                rq = rq.header("Content-Type", "application/json").body(bytes.clone());
            } else if !read {
                // Xbox answers 411 (Length Required) to a PUT/DELETE that has no Content-Length,
                // the lock request among them: say the empty body out loud.
                rq = rq.header("Content-Length", "0").body(Vec::new());
            }
            for (k, v) in extra {
                rq = rq.header(*k, *v);
            }
            let answer = rq
                .send()
                .and_then(|r| {
                    let status = r.status().as_u16();
                    let etag = r.headers().get("etag").and_then(|v| v.to_str().ok()).map(|s| s.to_string());
                    let retry_after = r.headers().get("retry-after").and_then(|v| v.to_str().ok()).and_then(|s| s.trim().parse::<u64>().ok());
                    let body = r.bytes()?.to_vec();
                    Ok(Answer { status, etag, retry_after, body })
                })
                .map_err(|e| format!("conectar con Xbox: {}", e.without_url()));
            match self.settle(answer, read, stage, &mut attempt) {
                Some(r) => return r,
                None => continue,
            }
        }
    }

    /// What to do with one answer: Some to return it, None to ask again (after waiting). Reads are
    /// asked again when no answer comes or the service is busy; writes only when it said 429.
    fn settle(&self, answer: Result<Answer, String>, read: bool, stage: &str, attempt: &mut u32) -> Option<Res<Answer>> {
        match answer {
            Err(e) => {
                self.note(format!("{stage} sin respuesta"));
                if read && *attempt < 3 {
                    *attempt += 1;
                    self.pause(1 << *attempt);
                    return None;
                }
                Some(Err(e))
            }
            Ok(a) => {
                self.note(format!("{stage} {}", a.status));
                let again = a.status == 429 || (read && matches!(a.status, 500 | 502 | 503 | 504));
                if again && *attempt < 3 {
                    let wait = a.retry_after.unwrap_or(2 << *attempt).min(30);
                    *attempt += 1;
                    self.pause(wait);
                    return None;
                }
                Some(Ok(a))
            }
        }
    }

    // ----- the lock, remembered on disk -----

    fn locks(&self) -> BTreeMap<String, HeldLock> {
        std::fs::read_to_string(&self.lock_file).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    fn write_locks(&self, m: &BTreeMap<String, HeldLock>) {
        if m.is_empty() {
            let _ = std::fs::remove_file(&self.lock_file);
            return;
        }
        if let Some(p) = self.lock_file.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let tmp = self.lock_file.with_extension("tmp");
        if std::fs::write(&tmp, serde_json::to_vec_pretty(m).unwrap()).is_ok() {
            let _ = std::fs::rename(&tmp, &self.lock_file);
        }
    }

    fn remembered(&self) -> Option<HeldLock> {
        self.locks().get(&self.x.xuid).filter(|l| now_s().saturating_sub(l.since) <= LOCK_MEMORY && !l.ext.is_empty() && l.ext.len() <= 64).cloned()
    }

    fn remember(&self, ext: &str, uploaded: bool) {
        let mut m = self.locks();
        let old = m.get(&self.x.xuid).filter(|l| l.ext == ext).cloned();
        m.insert(self.x.xuid.clone(), HeldLock { ext: ext.to_string(), since: old.as_ref().map(|o| o.since).unwrap_or_else(now_s), uploaded: uploaded || old.is_some_and(|o| o.uploaded) });
        self.write_locks(&m);
    }

    fn forget(&self) {
        let mut m = self.locks();
        if m.remove(&self.x.xuid).is_some() {
            self.write_locks(&m);
        }
    }

    /// Takes the account's lock, with the id a run that didn't give its lock back used, else a new
    /// one. While another device holds it, waits and asks again (LOCK_WAITS), until «cancelar».
    /// When a request gets no answer the lock may have been given: `self.lock` stays set and the
    /// caller gives it back as after any other failure.
    fn take_lock(&mut self, progress: &dyn Fn(u64, u64, &str)) -> Res<()> {
        let left = self.remembered();
        let ext = match &left {
            Some(l) => l.ext.clone(),
            None => {
                let mut id = [0u8; 16];
                p256::elliptic_curve::rand_core::RngCore::fill_bytes(&mut p256::elliptic_curve::rand_core::OsRng, &mut id);
                base64::engine::general_purpose::STANDARD.encode(id)
            }
        };
        // Written before the request: an answer that never comes still leaves it known.
        self.remember(&ext, false);
        self.lock = Some(ext);
        let give_up = |me: &mut Cloud| {
            me.lock = None;
            if left.is_none() {
                me.forget();
            }
        };
        let tries = self.lock_waits.len();
        for attempt in 0..=tries {
            if self.cancelled() {
                give_up(self);
                return Err("cancelado".into());
            }
            let a = self.call("PUT", "/lock?friendlyName=Ocaso", None, &[("x-xbl-lock-ver", "1")], "bloqueo")?;
            if a.ok() {
                return Ok(());
            }
            if a.status == 409 {
                if attempt < tries {
                    let secs = a.retry_after.map(|s| s.clamp(5, 120)).unwrap_or(self.lock_waits[attempt]);
                    progress(0, 0, &format!("la nube está ocupada por otro dispositivo: espero {secs} s (intento {} de {tries})", attempt + 1));
                    if self.pause(secs) {
                        give_up(self);
                        return Err("cancelado".into());
                    }
                    continue;
                }
                give_up(self);
                return Err(locked_msg("bloquear tu nube"));
            }
            give_up(self);
            return Err(fail(&a, "bloquear tu nube"));
        }
        unreachable!()
    }

    /// Gives the lock back, asking twice when the first answer doesn't come. The id stays on disk
    /// until the cloud answers. Err is a warning for the player: the lock may still be held.
    fn release_lock(&mut self, uploaded: bool) -> Res<()> {
        let Some(ext) = self.lock.clone() else { return Ok(()) };
        self.remember(&ext, uploaded);
        let uploaded = self.remembered().map(|l| l.uploaded).unwrap_or(uploaded);
        let mut why = String::new();
        for attempt in 0..2 {
            match self.call("DELETE", &format!("/lock?newSavesUploaded={uploaded}"), None, &[], "soltar") {
                Ok(a) if a.ok() || a.status == 404 => {
                    self.forget();
                    self.lock = None;
                    return Ok(());
                }
                Ok(a) if a.status != 429 && a.status < 500 => {
                    // answered: there is no lock of ours to give back, or it isn't ours
                    self.forget();
                    self.lock = None;
                    return Err(format!("Xbox no aceptó soltar el bloqueo de tu nube (HTTP {}).", a.status));
                }
                Ok(a) => why = format!("HTTP {}", a.status),
                Err(e) => why = e,
            }
            if attempt == 0 {
                self.pause(1);
            }
        }
        self.lock = None;
        Err(format!("No se pudo soltar el bloqueo de tu nube ({why}). Ocaso lo volverá a intentar en la próxima subida; mientras, la Xbox puede decir que la nube está ocupada."))
    }

    /// Gives back a lock an earlier run may still hold. None when there is none.
    fn release_leftover(&mut self) -> Option<Res<()>> {
        let left = self.remembered()?;
        self.lock = Some(left.ext.clone());
        Some(self.release_lock(left.uploaded))
    }

    // ----- reading -----

    /// Every container of the cloud's list, page by page. None when the account has none.
    fn list_all(&self) -> Res<Option<Vec<Value>>> {
        let mut out: Vec<Value> = vec![];
        let mut token: Option<String> = None;
        let mut seen = HashSet::new();
        for _ in 0..200 {
            let q = match &token {
                Some(t) => format!("?maxItems=100&continuationToken={}", enc(t)),
                None => "?maxItems=100".to_string(),
            };
            let a = self.call("GET", &q, None, &[], "lista")?;
            if a.status == 404 && token.is_none() {
                return Ok(None);
            }
            if !a.ok() {
                return Err(fail(&a, "ver tus partidas"));
            }
            let v = a.json();
            let batch = v["blobs"].as_array().ok_or("Xbox dio una lista de partidas que no se entiende")?;
            for b in batch {
                let Some(name) = b["fileName"].as_str() else { continue };
                if let Some(prev) = out.iter().find(|p| p["fileName"].as_str() == Some(name)) {
                    if prev != b {
                        return Err(format!("la lista de la nube tiene dos «{name}» distintas: no se toca nada"));
                    }
                    continue;
                }
                out.push(b.clone());
            }
            match v["pagingInfo"]["continuationToken"].as_str().filter(|t| !t.is_empty()) {
                Some(t) => {
                    if !seen.insert(t.to_string()) {
                        return Err("la lista de la nube se repite: no se toca nada".into());
                    }
                    token = Some(t.to_string());
                }
                None => return Ok(Some(out)),
            }
        }
        Err("la lista de la nube no se acaba: no se toca nada".into())
    }

    fn manifest(&self, file_name: &str) -> Res<Manifest> {
        let a = self.call("GET", &format!("/{}", enc(file_name)), None, &[], "ranura")?;
        if !a.ok() {
            return Err(fail(&a, "leer la ranura"));
        }
        let parts = parse_atoms(&a.json()).ok_or("Xbox dio una ranura que no se entiende")?;
        Ok(Manifest { parts, etag: a.etag.filter(|e| !e.is_empty()), raw: a.body })
    }

    fn read_atom(&self, atom: &str) -> Res<Vec<u8>> {
        let id = if atom.contains(',') { atom.to_string() } else { format!("{atom},binary") };
        let a = self.call("GET", &format!("/{}", enc(&id)), None, &[], "parte")?;
        if !a.ok() {
            return Err(fail(&a, "leer una parte"));
        }
        Ok(a.body)
    }

    // ----- writing -----

    fn blob_ok(&self, uri: &str) -> bool {
        if let Some(p) = &self.blob_prefix {
            return uri.starts_with(p.as_str());
        }
        let Ok(u) = reqwest::Url::parse(uri) else { return false };
        u.scheme() == "https"
            && u.port().is_none()
            && u.username().is_empty()
            && u.host_str().and_then(|h| h.strip_suffix(".blob.core.windows.net")).is_some_and(|acct| (3..=24).contains(&acct.len()) && acct.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()))
    }

    /// Sends one part as a new atom; returns its id. Each block has its own time limit and is
    /// sent again (same block id, which Azure just overwrites) when it fails.
    fn put_atom(&self, data: &[u8], label: &str, progress: &dyn Fn(u64, u64, &str)) -> Res<String> {
        let id = guid();
        let a = self.call("POST", &format!("/atoms/{id}"), Some(&json!({ "size": data.len() })), &[], "preparar")?;
        if !a.ok() {
            return Err(fail(&a, "preparar la subida"));
        }
        let v = a.json();
        let uri = v["blobUri"].as_str().or(v["BlobUri"].as_str()).ok_or("Xbox no dio dónde subir")?.to_string();
        if !self.blob_ok(&uri) {
            return Err("Xbox dio una dirección de subida que no es de Microsoft: no se envía nada".into());
        }
        let sep = if uri.contains('?') { '&' } else { '?' };
        let mut ids = vec![];
        let what = format!("subiendo {label}");
        let mut done = 0u64;
        for (i, chunk) in data.chunks(self.block.max(1)).enumerate() {
            let bid = base64::engine::general_purpose::STANDARD.encode((i as u32).to_le_bytes());
            let url = format!("{uri}{sep}comp=block&blockid={}", enc(&bid));
            let mut tries = 0;
            loop {
                let sent = self.c.put(&url).timeout(Duration::from_secs(120)).header("x-ms-blob-type", "BlockBlob").header("Content-Type", "application/octet-stream").body(chunk.to_vec()).send();
                let (status, why) = match sent {
                    Ok(r) => (Some(r.status().as_u16()), format!("HTTP {}", r.status().as_u16())),
                    Err(e) => (None, e.without_url().to_string()),
                };
                self.note(format!("bloque {}", status.map(|s| s.to_string()).unwrap_or_else(|| "sin respuesta".into())));
                match status {
                    Some(s) if (200..300).contains(&s) => break,
                    Some(s) if s != 429 && s < 500 => return Err(format!("no se pudo subir un trozo (HTTP {s})")),
                    _ => {}
                }
                tries += 1;
                if tries >= 4 {
                    return Err(format!("no se pudo subir un trozo tras 4 intentos ({why})"));
                }
                if self.pause(1 << tries) {
                    return Err("cancelado".into());
                }
            }
            ids.push(bid);
            done += chunk.len() as u64;
            progress(done, data.len() as u64, &what);
        }
        let a = self.call("POST", &format!("/atoms/{id}?commit=true"), Some(&json!({ "blockIds": ids, "size": data.len() })), &[], "cerrar")?;
        if !a.ok() {
            return Err(fail(&a, "cerrar la subida"));
        }
        Ok(id)
    }
}

// ---------- checking a save before it goes up ----------

/// What Ocaso reads from a save to decide whether it may go to the cloud.
#[derive(Serialize, Clone, Default)]
pub struct SaveCheck {
    /// The slot the save says it is, inside ("SARC0003").
    pub slot: String,
    pub label: String,
    pub title: String,
    /// Unix seconds, 0 when unknown.
    pub saved: i64,
    pub problems: Vec<String>,
}

/// The game's own checks on a story save for Xbox/PC: an ASAV container of version 2, encrypted
/// with its integrity trailer (flags 0x180), a story save (kind 1), its header checksum right, a
/// story slot inside, and a "Save Game Header" that is exactly the one the data calls for.
pub fn check_save(parts: &[(String, Vec<u8>)]) -> SaveCheck {
    let mut out = SaveCheck::default();
    let find = |n: &str| parts.iter().find(|(p, _)| p.eq_ignore_ascii_case(n)).map(|(_, d)| d.as_slice());
    let (data, header) = (find(DATA), find(HEADER));
    if parts.len() != 2 || data.is_none() || header.is_none() {
        out.problems.push("la partida tiene que tener solo sus dos partes, «Save Game Data» y «Save Game Header»".into());
    }
    if let Some(data) = data {
        match crate::ps5::parse_header(data) {
            Err(e) => out.problems.push(e),
            Ok(h) => {
                out.slot = h.slot.clone();
                out.title = h.title.clone();
                out.saved = h.timestamp as u32 as i64;
                if h.version != 2 {
                    out.problems.push(format!("no es una partida de Xbox/PC (formato {}): las de PS5 hay que convertirlas antes", h.version));
                }
                if h.flags != 0x180 {
                    out.problems.push(format!("los datos tienen un formato raro (0x{:X})", h.flags));
                }
                let kind = u32_le(data, 0x08);
                if kind != 1 {
                    out.problems.push(format!("no es una partida de historia (tipo {kind})"));
                }
                if !h.checksum_ok {
                    out.problems.push("la comprobación de la cabecera de los datos no cuadra (¿partida dañada?)".into());
                }
                if h.stored as usize > data.len() {
                    out.problems.push("los datos están cortados".into());
                }
                if !crate::transfer::is_story(&h.slot) {
                    out.problems.push(format!("por dentro dice ser «{}», que no es una ranura de historia", h.slot));
                }
                if let Some(hd) = header {
                    if hd != crate::ps5::header_file(data).as_slice() {
                        out.problems.push("la cabecera («Save Game Header») no corresponde a estos datos".into());
                    }
                }
            }
        }
    }
    out.label = crate::transfer::describe(&out.slot);
    out
}

// ---------- the record of uploads ----------

#[derive(Serialize, Deserialize, Clone, Default)]
struct EntryPart {
    nombre: String,
    bytes: u64,
    sha256: String,
}

/// One line of nube-xbox\subidas.jsonl. Never a token.
#[derive(Serialize, Deserialize, Clone, Default)]
struct Entry {
    fecha: String,
    /// "subida" or "deshacer"
    tipo: String,
    gamertag: String,
    ranura: String,
    titulo: String,
    fecha_partida: i64,
    #[serde(default)]
    partes: Vec<EntryPart>,
    /// "subida", "sin-cambios", "cambiada-sin-comprobar", "otra-partida", "incierto", "rechazada"
    resultado: String,
    #[serde(default)]
    error: String,
    #[serde(default)]
    aviso: String,
    /// Each request's step and HTTP answer.
    #[serde(default)]
    http: Vec<String>,
    /// The folder with the slot as it was before.
    #[serde(default)]
    copia: String,
    #[serde(default)]
    antes_titulo: String,
    #[serde(default)]
    antes_fecha: i64,
    /// The slot's parts once switched: «deshacer» only goes ahead while the slot still has these.
    #[serde(default)]
    atomos_despues: Vec<(String, String)>,
    /// For «deshacer»: the `fecha` of the upload it undoes.
    #[serde(default)]
    deshace: String,
}

fn record(records: &Path, e: &Entry) {
    use std::io::Write;
    let _ = std::fs::create_dir_all(records);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(records.join("subidas.jsonl")) {
        let _ = writeln!(f, "{}", serde_json::to_string(e).unwrap_or_default());
    }
}

fn entries(records: &Path) -> Vec<Entry> {
    std::fs::read_to_string(records.join("subidas.jsonl")).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

/// The newest upload of this account that the slot may still be put back from.
fn last_undoable(records: &Path, gamertag: &str) -> Option<Entry> {
    let all = entries(records);
    let switched = |e: &Entry| e.resultado == "subida" || e.resultado == "cambiada-sin-comprobar";
    let undone: HashSet<String> = all.iter().filter(|e| e.tipo == "deshacer" && switched(e)).map(|e| e.deshace.clone()).collect();
    all.into_iter().rev().filter(|e| e.gamertag.eq_ignore_ascii_case(gamertag)).find(|e| e.tipo == "subida" && switched(e) && !e.copia.is_empty() && !e.atomos_despues.is_empty() && !undone.contains(&e.fecha))
}

/// «deshacer la última subida», as the page shows it.
#[derive(Serialize, Clone)]
pub struct UndoInfo {
    pub date: String,
    pub slot: String,
    pub label: String,
    /// What went up.
    pub title: String,
    /// What the slot had before, which comes back.
    pub back_title: String,
    pub back_saved: i64,
}

pub fn undo_info(dir: &Path, gamertag: &str) -> Option<UndoInfo> {
    let e = last_undoable(&records_dir(dir), gamertag)?;
    Some(UndoInfo { date: e.fecha, label: crate::transfer::describe(&e.ranura), slot: e.ranura, title: e.titulo, back_title: e.antes_titulo, back_saved: e.antes_fecha })
}

// ---------- the cloud's slots ----------

#[derive(Serialize, Clone)]
pub struct CloudSlot {
    /// "SARC0003"
    pub name: String,
    /// "Ranura 4"
    pub label: String,
    pub display: String,
    pub client_file_time: String,
    pub size: u64,
    /// From the slot's "Save Game Header": empty when it couldn't be read.
    pub title: String,
    pub saved: i64,
}

pub struct CloudList {
    pub gamertag: String,
    pub slots: Vec<CloudSlot>,
    /// A lock of an earlier upload that couldn't be given back.
    pub lock_pending: bool,
}

/// The story slots the cloud has now (only these can be replaced), with what each holds.
pub fn cloud_slots(dir: &Path) -> Res<CloudList> {
    let cloud = Cloud::open(dir)?;
    let slots = list_slots(&cloud)?;
    Ok(CloudList { gamertag: cloud.x.gamertag.clone(), slots, lock_pending: cloud.remembered().is_some() })
}

fn list_slots(cloud: &Cloud) -> Res<Vec<CloudSlot>> {
    let Some(list) = cloud.list_all()? else { return Ok(vec![]) };
    let mut out = vec![];
    for b in &list {
        let Some(f) = b["fileName"].as_str() else { continue };
        let Some(name) = slot_of(f).map(|s| s.to_uppercase()) else { continue };
        if !crate::transfer::is_story(&name) {
            continue;
        }
        let (mut title, mut saved) = (String::new(), 0);
        // The 296-byte header has the save's time at 0x10 and its title (UTF-16) at 0x24.
        if let Ok(m) = cloud.manifest(f) {
            if let Some((_, atom)) = m.parts.iter().find(|(n, _)| n.eq_ignore_ascii_case(HEADER)) {
                if let Ok(h) = cloud.read_atom(atom) {
                    if h.len() == 296 && u32_le(&h, 0) == 6 {
                        saved = u32_le(&h, 0x10) as i64;
                        title = utf16z(&h[0x24..0x124]);
                    }
                }
            }
        }
        out.push(CloudSlot {
            label: crate::transfer::describe(&name),
            display: b["displayName"].as_str().unwrap_or(&name).to_string(),
            client_file_time: b["clientFileTime"].as_str().unwrap_or_default().to_string(),
            size: b["size"].as_u64().unwrap_or(0),
            title,
            saved,
            name,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// «soltar el bloqueo»: gives back a lock an earlier upload couldn't.
pub fn release_leftover_now(dir: &Path) -> Res<String> {
    let mut cloud = Cloud::open(dir)?;
    match cloud.release_leftover() {
        None => Ok("No había ningún bloqueo pendiente.".into()),
        Some(Ok(())) => Ok("Bloqueo soltado: la Xbox ya puede usar la nube.".into()),
        Some(Err(w)) => Err(w),
    }
}

// ---------- uploading ----------

/// Where a failed run left the cloud.
enum Outcome {
    /// The save or the slot can't be used: nothing was asked of the cloud.
    Rejected,
    /// Nothing was sent that changes the slot.
    NotWritten,
    /// The switch was attempted, and the slot is as before.
    Same,
    /// The slot has the new save and it reads back right (only the answer was lost).
    Done,
    NewUnverified(String),
    Other,
    Unknown(String),
}

#[derive(Default)]
struct Steps {
    before: Vec<(String, String)>,
    before_title: String,
    before_saved: i64,
    etag: String,
    new: Vec<(String, String)>,
    attempted: bool,
    switched: bool,
    copy: Option<PathBuf>,
    after: Vec<(String, String)>,
}

struct Target<'a> {
    file_name: &'a str,
    cloud_slot: &'a str,
    display: &'a str,
    listed: &'a Value,
    backup: &'a Path,
    undo: Option<&'a Entry>,
}

/// Copies the slot as it is now into `backup\<slot>`: its parts (as files transfer.rs reads),
/// the raw manifest and what the list says about it. The slot is read again afterwards and the
/// files are read back from disk: a copy that doesn't match is an error.
fn backup_slot(cloud: &Cloud, t: &Target, m: &Manifest) -> Res<(PathBuf, SaveCheck)> {
    let folder = t.backup.join(safe_name(t.cloud_slot));
    std::fs::create_dir_all(&folder).map_err(err("crear la carpeta de la copia"))?;
    let mut got: Vec<(String, Vec<u8>)> = vec![];
    let mut meta = vec![];
    for (n, atom) in &m.parts {
        let bytes = cloud.read_atom(atom)?;
        let f = folder.join(safe_name(n));
        std::fs::write(f.with_extension("part"), &bytes).map_err(err("guardar la copia de la ranura"))?;
        std::fs::rename(f.with_extension("part"), &f).map_err(err("guardar la copia de la ranura"))?;
        meta.push(json!({ "nombre": n, "atomo": atom, "bytes": bytes.len(), "sha256": sha256_hex(&bytes) }));
        got.push((n.clone(), bytes));
    }
    std::fs::write(folder.join("manifiesto.json"), &m.raw).map_err(err("guardar la copia de la ranura"))?;
    let again = cloud.manifest(t.file_name)?;
    if !same_atoms(&again.parts, &m.parts) || again.etag != m.etag {
        return Err("la ranura cambió mientras se copiaba".into());
    }
    for (n, bytes) in &got {
        if std::fs::read(folder.join(safe_name(n))).ok().as_ref() != Some(bytes) {
            return Err("la copia de la ranura no se guardó bien en este PC".into());
        }
    }
    let check = check_save(&got);
    let info = json!({
        "ranura": t.cloud_slot, "fileName": t.file_name, "displayName": t.listed["displayName"], "clientFileTime": t.listed["clientFileTime"],
        "size": t.listed["size"], "etag": m.etag, "gamertag": cloud.x.gamertag, "fecha": now_iso(), "titulo": check.title, "fecha_partida": check.saved, "partes": meta,
    });
    std::fs::write(folder.join("copia.json"), serde_json::to_vec_pretty(&info).unwrap()).map_err(err("guardar la copia de la ranura"))?;
    Ok((folder, check))
}

/// The slot points at the new parts and each reads back byte for byte. Returns its parts.
fn verify(cloud: &Cloud, file_name: &str, new: &[(String, String)], parts: &[(String, &[u8])]) -> Res<Vec<(String, String)>> {
    let after = cloud.manifest(file_name)?;
    for (n, id) in new {
        let atom = after.parts.iter().find(|(m, _)| m.eq_ignore_ascii_case(n)).map(|(_, a)| a.clone()).ok_or("la nube no tiene la parte nueva")?;
        if atom_id(&atom) != *id {
            return Err(format!("la ranura no apunta a lo subido ({n})"));
        }
        let want = parts.iter().find(|(m, _)| m == n).map(|(_, d)| *d).unwrap_or_default();
        if cloud.read_atom(&atom)? != want {
            return Err(format!("lo que hay en la nube no coincide con lo subido ({n})"));
        }
    }
    Ok(after.parts)
}

/// Everything done with the lock held. `st` says how far it got.
fn steps(cloud: &Cloud, st: &mut Steps, t: &Target, parts: &[(String, &[u8])], progress: &dyn Fn(u64, u64, &str)) -> Res<()> {
    let m = cloud.manifest(t.file_name)?;
    let list_etag = t.listed["etag"].as_str().or(t.listed["ETag"].as_str()).filter(|e| !e.is_empty()).map(|s| s.to_string());
    st.etag = m.etag.clone().or(list_etag).ok_or("Xbox no dio la versión de la ranura (ETag): sin ella no se puede subir con seguridad")?;
    st.before = m.parts.clone();
    let mut names: Vec<String> = m.parts.iter().map(|(n, _)| n.to_lowercase()).collect();
    names.sort();
    if names != [DATA.to_lowercase(), HEADER.to_lowercase()] {
        return Err(format!("la ranura de la nube tiene otras partes ({}): no se toca", m.parts.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", ")));
    }
    if let Some(u) = t.undo {
        if !same_atoms(&m.parts, &u.atomos_despues) {
            return Err("la ranura ha cambiado desde aquella subida (¿has jugado en la Xbox?): deshacerla borraría lo nuevo".into());
        }
    }
    progress(0, 0, "guardando una copia de la ranura");
    let (copy, was) = backup_slot(cloud, t, &m)?;
    st.copy = Some(copy);
    st.before_title = was.title;
    st.before_saved = was.saved;
    if cloud.cancelled() {
        return Err("cancelado".into());
    }
    for (n, data) in parts {
        progress(0, data.len() as u64, &format!("subiendo {n}"));
        let id = cloud.put_atom(data, n, progress)?;
        st.new.push((n.clone(), id));
    }
    // Switch the slot only if it is still as it was read.
    let again = cloud.manifest(t.file_name)?;
    if !same_atoms(&again.parts, &st.before) || again.etag.as_ref().is_some_and(|e| *e != st.etag) {
        return Err("la partida cambió en la nube mientras se subía (¿está el juego abierto en la Xbox?)".into());
    }
    if cloud.cancelled() {
        return Err("cancelado".into());
    }
    // From here the slot may change: the lock is released saying so, also after a crash.
    st.attempted = true;
    if let Some(l) = &cloud.lock {
        cloud.remember(l, true);
    }
    let atoms: Vec<Value> = st.before.iter().map(|(n, _)| json!({ "name": n, "atom": st.new.iter().find(|(m, _)| m.eq_ignore_ascii_case(n)).map(|(_, id)| id.clone()).unwrap_or_default() })).collect();
    let q = format!("/savedgames/{}?clientFileTime={}&displayName={}", enc(t.cloud_slot), enc(&now_iso()), enc(t.display));
    let a = cloud.call("PUT", &q, Some(&json!({ "atoms": atoms })), &[("If-Match", st.etag.as_str())], "cambiar")?;
    if !a.ok() {
        return Err(fail(&a, "cambiar la ranura"));
    }
    st.switched = true;
    progress(0, 0, "comprobando la nube");
    st.after = verify(cloud, t.file_name, &st.new, parts)?;
    Ok(())
}

/// After a failure once the switch was attempted: what the slot has now.
fn aftermath(cloud: &Cloud, st: &mut Steps, file_name: &str, parts: &[(String, &[u8])]) -> Outcome {
    let now = match cloud.manifest(file_name) {
        Ok(m) => m,
        Err(e) => return Outcome::Unknown(e),
    };
    if same_atoms(&now.parts, &st.before) {
        return Outcome::Same;
    }
    let points_new = st.new.iter().all(|(n, id)| now.parts.iter().any(|(m, a)| m.eq_ignore_ascii_case(n) && atom_id(a) == *id));
    if !points_new {
        return Outcome::Other;
    }
    st.after = now.parts.clone();
    match verify(cloud, file_name, &st.new, parts) {
        Ok(p) => {
            st.after = p;
            Outcome::Done
        }
        Err(e) => Outcome::NewUnverified(e),
    }
}

/// The failure's message for the player (what happened, what the cloud has, the lock, the copy)
/// and its line in the record.
fn finish(cloud: &Cloud, records: &Path, entry: &mut Entry, reason: String, outcome: Outcome, warn: Option<String>, copy: Option<&Path>) -> String {
    let (res, state) = match &outcome {
        Outcome::Rejected => ("rechazada", "No se ha cambiado nada en tu nube.".to_string()),
        Outcome::NotWritten | Outcome::Done => ("sin-cambios", "No se ha cambiado nada en tu nube.".to_string()),
        Outcome::Same => ("sin-cambios", "Tu nube sigue como estaba: no se ha cambiado nada.".to_string()),
        Outcome::NewUnverified(e) => ("cambiada-sin-comprobar", format!("Ojo: la ranura ya tiene la partida nueva, pero no se pudo comprobar ({e}). Si en la Xbox no carga bien, usa «deshacer la última subida».")),
        Outcome::Other => ("otra-partida", "Ojo: la ranura tiene ahora otra partida, ni la de antes ni la subida (¿la Xbox guardó a la vez?).".to_string()),
        Outcome::Unknown(e) => ("incierto", format!("No se ha podido saber si la nube cambió ({e}): mira la ranura en la Xbox antes de jugar.")),
    };
    let mut msg = format!("{reason}. {state}");
    if let Some(w) = &warn {
        msg.push(' ');
        msg.push_str(w);
    }
    if let Some(c) = copy {
        msg.push_str(&format!(" La copia de cómo estaba la ranura está en {}.", c.display()));
    }
    entry.resultado = res.into();
    entry.error = reason;
    entry.aviso = warn.unwrap_or_default();
    entry.copia = copy.map(|c| c.display().to_string()).unwrap_or_default();
    entry.http = cloud.log.borrow().clone();
    record(records, entry);
    msg
}

/// "la Ranura 4", "el autoguardado".
fn the_slot(slot: &str) -> String {
    if slot == "SARC0015" { "el autoguardado".into() } else { format!("la {}", crate::transfer::describe(slot)) }
}

/// One run: checks, lock, copy, upload, switch, read back, release, record. `undo` is the upload
/// this run puts back (the slot must still be as that upload left it).
fn run(cloud: &mut Cloud, records: &Path, slot: &str, parts: &[(String, Vec<u8>)], backup: &Path, undo: Option<&Entry>, progress: &dyn Fn(u64, u64, &str)) -> Res<String> {
    let check = check_save(parts);
    let mut entry = Entry {
        fecha: now_iso(),
        tipo: if undo.is_some() { "deshacer" } else { "subida" }.into(),
        gamertag: cloud.x.gamertag.clone(),
        ranura: slot.to_string(),
        titulo: check.title.clone(),
        fecha_partida: check.saved,
        partes: parts.iter().map(|(n, d)| EntryPart { nombre: n.clone(), bytes: d.len() as u64, sha256: sha256_hex(d) }).collect(),
        deshace: undo.map(|u| u.fecha.clone()).unwrap_or_default(),
        ..Default::default()
    };
    let mut problems = check.problems.clone();
    if !crate::transfer::is_story(slot) {
        problems.insert(0, format!("«{slot}» no es una ranura de historia: Ocaso solo sube a las ranuras 1 a 15 y al autoguardado"));
    } else if problems.is_empty() && check.slot != slot {
        problems.push(format!("por dentro esta partida es «{}» y solo puede ir a esa ranura, no a «{}»", crate::transfer::describe(&check.slot), crate::transfer::describe(slot)));
    }
    if !problems.is_empty() {
        return Err(finish(cloud, records, &mut entry, format!("no se sube: {}", problems.join("; ")), Outcome::Rejected, None, None));
    }
    let ordered: Vec<(String, &[u8])> = [DATA, HEADER].iter().filter_map(|n| parts.iter().find(|(p, _)| p.eq_ignore_ascii_case(n)).map(|(_, d)| (n.to_string(), d.as_slice()))).collect();
    if cloud.remembered().is_some() {
        progress(0, 0, "soltando un bloqueo anterior");
        let _ = cloud.release_leftover();
    }
    progress(0, 0, "buscando la ranura en tu nube");
    let found = cloud.list_all().and_then(|l| {
        l.unwrap_or_default()
            .into_iter()
            .find(|b| b["fileName"].as_str().and_then(slot_of).is_some_and(|s| s.eq_ignore_ascii_case(slot)))
            .ok_or_else(|| format!("en la nube no hay {}: Ocaso solo sustituye ranuras que ya existen. Guarda una vez en esa ranura desde la Xbox", crate::transfer::describe(slot)))
    });
    let listed = match found {
        Ok(b) => b,
        Err(e) => return Err(finish(cloud, records, &mut entry, e, Outcome::NotWritten, None, None)),
    };
    let file_name = listed["fileName"].as_str().unwrap_or_default().to_string();
    let cloud_slot = slot_of(&file_name).unwrap_or(slot).to_string();
    let display = listed["displayName"].as_str().filter(|s| !s.is_empty()).unwrap_or(&cloud_slot).to_string();
    progress(0, 0, "bloqueando tu nube");
    if let Err(e) = cloud.take_lock(progress) {
        // only set when a request got no answer: the lock may be ours
        let warn = cloud.release_lock(false).err();
        return Err(finish(cloud, records, &mut entry, e, Outcome::NotWritten, warn, None));
    }
    let target = Target { file_name: &file_name, cloud_slot: &cloud_slot, display: &display, listed: &listed, backup, undo };
    let mut st = Steps::default();
    let result = steps(cloud, &mut st, &target, &ordered, progress);
    let outcome = match &result {
        Ok(()) => Outcome::Done,
        Err(_) if !st.attempted => Outcome::NotWritten,
        Err(_) => aftermath(cloud, &mut st, &file_name, &ordered),
    };
    let warn = cloud.release_lock(st.attempted || st.switched).err();
    entry.antes_titulo = st.before_title.clone();
    entry.antes_fecha = st.before_saved;
    entry.atomos_despues = st.after.clone();
    let copy = st.copy.clone();
    if let (Err(e), false) = (&result, matches!(outcome, Outcome::Done)) {
        return Err(finish(cloud, records, &mut entry, e.clone(), outcome, warn, copy.as_deref()));
    }
    if let Err(e) = &result {
        entry.aviso = format!("la respuesta se perdió ({e}), pero la nube tiene la partida y coincide");
    }
    let title = if check.title.is_empty() { crate::transfer::describe(slot) } else { check.title.clone() };
    let what = if undo.is_some() {
        format!("Deshecho: {} vuelve a tener «{title}» en la nube de {}.", the_slot(slot), cloud.x.gamertag)
    } else {
        format!("«{title}» ya está en la nube de {}, en {}.", cloud.x.gamertag, the_slot(slot))
    };
    let mut msg = format!("{what} Espera un minuto antes de abrir el juego en la Xbox; si sale un conflicto de partidas, elige la de la nube.");
    if let Some(w) = &warn {
        msg.push(' ');
        msg.push_str(w);
    }
    if let Some(c) = &copy {
        msg.push_str(&format!(" La copia de cómo estaba la ranura está en {}.", c.display()));
    }
    entry.resultado = "subida".into();
    if let Some(w) = warn {
        entry.aviso = if entry.aviso.is_empty() { w } else { format!("{}; {w}", entry.aviso) };
    }
    entry.copia = copy.map(|c| c.display().to_string()).unwrap_or_default();
    entry.http = cloud.log.borrow().clone();
    record(records, &entry);
    Ok(msg)
}

/// Replaces cloud slot `slot` with `parts` ("Save Game Data", "Save Game Header"). The slot as it
/// was is copied into `backup` first, with the lock held. Returns a line for the player.
pub fn upload(dir: &Path, slot: &str, parts: &[(String, Vec<u8>)], backup: &Path, progress: &dyn Fn(u64, u64, &str)) -> Res<String> {
    CANCEL.store(false, Ordering::SeqCst);
    // Checked before signing in too: a save that can't go up costs no request.
    let check = check_save(parts);
    if !check.problems.is_empty() {
        return Err(format!("no se sube: {}. No se ha cambiado nada en tu nube.", check.problems.join("; ")));
    }
    progress(0, 0, "entrando en Xbox");
    let mut cloud = Cloud::open(dir)?;
    run(&mut cloud, &records_dir(dir), slot, parts, backup, None, progress)
}

/// Puts back the slot the newest upload of this account replaced, from the copy made then, while
/// the slot still has what that upload left. It is an upload like any other (with its own copy).
pub fn undo(dir: &Path, backup: &Path, progress: &dyn Fn(u64, u64, &str)) -> Res<String> {
    CANCEL.store(false, Ordering::SeqCst);
    progress(0, 0, "entrando en Xbox");
    let mut cloud = Cloud::open(dir)?;
    run_undo(&mut cloud, &records_dir(dir), backup, progress)
}

fn run_undo(cloud: &mut Cloud, records: &Path, backup: &Path, progress: &dyn Fn(u64, u64, &str)) -> Res<String> {
    let e = last_undoable(records, &cloud.x.gamertag).ok_or("no hay ninguna subida que deshacer con esta cuenta")?;
    let folder = PathBuf::from(&e.copia);
    let mut parts = vec![];
    for n in [DATA, HEADER] {
        let d = std::fs::read(folder.join(n)).map_err(|_| format!("la copia de antes de la subida ya no está en {}", folder.display()))?;
        parts.push((n.to_string(), d));
    }
    run(cloud, records, &e.ranura, &parts, backup, Some(&e), progress)
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::{signature::Verifier, VerifyingKey};

    #[test]
    fn signature_header_verifies() {
        let key = SigningKey::random(&mut p256::elliptic_curve::rand_core::OsRng);
        let ts = 133_000_000_000_000_000u64;
        let h = base64::engine::general_purpose::STANDARD.decode(sign(&key, "POST", "https://user.auth.xboxlive.com/user/authenticate?a=1", "", b"{}", ts)).unwrap();
        assert_eq!(h.len(), 4 + 8 + 64);
        assert_eq!(&h[..4], &1u32.to_be_bytes());
        assert_eq!(&h[4..12], &ts.to_be_bytes());
        let mut payload = vec![0, 0, 0, 1, 0];
        payload.extend_from_slice(&ts.to_be_bytes());
        payload.push(0);
        payload.extend_from_slice(b"POST\0/user/authenticate?a=1\0\0{}\0");
        let sig = Signature::from_slice(&h[12..]).unwrap();
        VerifyingKey::from(&key).verify(&payload, &sig).unwrap();
        let jwk = proof_key(&key);
        assert_eq!(jwk["x"].as_str().unwrap().len(), 43);
    }

    #[test]
    fn names_are_safe() {
        assert_eq!(enc("SARC0000,savedgame"), "SARC0000,savedgame");
        assert_eq!(enc("a b/{c}"), "a%20b%2F%7Bc%7D");
        assert_eq!(safe_name("Save Game Data"), "Save Game Data");
        assert_eq!(safe_name("../x"), "_x");
        assert_eq!(slot_of("SARC0003,savedGame"), Some("SARC0003"));
        assert_eq!(slot_of("Player"), None);
        assert_eq!(atom_id("abcd-1,binary"), "ABCD-1");
    }

    /// Read-only: what Title Hub says about the game and how storage answers, without tokens.
    #[test]
    #[ignore = "uses the real session in OCASO_LOCAL"]
    fn diagnose() {
        let dir = PathBuf::from(std::env::var("OCASO_LOCAL").unwrap());
        let c = http().unwrap();
        let x = signed_in(&c, &dir).unwrap();
        println!("gamertag {}", x.gamertag);
        let hub: Value = get(&c, &x, &format!("https://titlehub.xboxlive.com/users/xuid({})/titles/titlehistory/decoration/scid,detail", x.xuid), "2", None).unwrap().json().unwrap();
        let titles = hub["titles"].as_array().cloned().unwrap_or_default();
        println!("titulos en el historial: {}", titles.len());
        for t in titles.iter().filter(|t| {
            let n = t["name"].as_str().unwrap_or("").to_lowercase();
            n.contains("grand theft") || n.contains("gta") || t["serviceConfigId"].as_str() == Some(SCID)
        }) {
            println!("{} | id {} | scid {:?} | pfn {:?} | devices {:?} | type {:?}", t["name"], t["titleId"], t["serviceConfigId"], t["pfn"], t["devices"], t["type"]);
            if let Some(scid) = t["serviceConfigId"].as_str() {
                for pfn in [t["pfn"].as_str(), None] {
                    let r = get(&c, &x, &format!("{STORAGE}/users/xuid({})/scids/{scid}", x.xuid), "107", pfn).unwrap();
                    let st = r.status();
                    let body = r.text().unwrap_or_default();
                    println!("  lista pfn={:?}: {st} {}", pfn.is_some(), &body.chars().take(200).collect::<String>());
                }
            }
        }
    }

    #[test]
    #[ignore = "real Microsoft sign-in: prints a code, waits up to 15 minutes"]
    fn real_login_and_download() {
        let dir = std::env::var("OCASO_LOCAL").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir().join("ocaso-xbox-test"));
        if load(&dir).is_none() {
            let (tx, rx) = std::sync::mpsc::channel();
            let code = login_start(&dir, move |r| tx.send(r).unwrap()).unwrap();
            println!("CODIGO {} en {}", code.user_code, code.verification_uri);
            println!("{:?}", rx.recv().unwrap());
        }
        let out = std::env::temp_dir().join("ocaso-xbox-descarga");
        println!("{:?}", download(&dir, &out, |d, t, s| println!("{s} {d}/{t}")));
    }

    // ---------- the upload, against a fake title storage on 127.0.0.1 ----------

    use std::collections::HashMap;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::sync::{Arc, Mutex};

    #[derive(Default, Clone)]
    struct FakeSlot {
        display: String,
        etag: u32,
        atoms: Vec<(String, String)>,
    }

    /// The fake cloud, and what it does wrong on purpose.
    #[derive(Default)]
    struct World {
        port: u16,
        slots: BTreeMap<String, FakeSlot>,
        atoms: HashMap<String, Vec<u8>>,
        staged: HashMap<String, BTreeMap<u32, Vec<u8>>>,
        uploaded: HashSet<String>,
        lock: Option<String>,
        /// "METHOD what" for every request, in order.
        calls: Vec<String>,
        if_match: Vec<String>,
        released: Vec<String>,
        lock_exts: Vec<String>,
        // misbehaviour
        busy_locks: u32,
        change_after_commit: bool,
        put_status: Option<u16>,
        drop_put_answer: bool,
        failing_releases: u32,
        no_etag: bool,
        corrupt_readback: bool,
        page: usize,
    }

    struct Req {
        method: String,
        path: String,
        query: Vec<(String, String)>,
        headers: HashMap<String, String>,
        body: Vec<u8>,
    }

    impl Req {
        fn q(&self, k: &str) -> Option<&str> {
            self.query.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
        }
        fn h(&self, k: &str) -> Option<&str> {
            self.headers.get(k).map(|s| s.as_str())
        }
    }

    fn unpct(s: &str) -> String {
        let b = s.as_bytes();
        let mut out = vec![];
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'%' && i + 3 <= b.len() {
                if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
            out.push(b[i]);
            i += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    type Reply = Option<(u16, Vec<(String, String)>, Vec<u8>)>;

    fn reply(status: u16, body: Value) -> Reply {
        Some((status, vec![], serde_json::to_vec(&body).unwrap()))
    }

    fn etag_of(w: &World, s: &FakeSlot) -> Vec<(String, String)> {
        if w.no_etag { vec![] } else { vec![("ETag".into(), format!("\"{}\"", s.etag))] }
    }

    fn handle(w: &mut World, r: &Req) -> Reply {
        let path = r.path.as_str();
        if let Some(id) = path.strip_prefix("/blob/") {
            w.calls.push("PUT bloque".into());
            let bid = r.q("blockid").unwrap_or_default().to_string();
            let n = u32::from_le_bytes(base64::engine::general_purpose::STANDARD.decode(&bid).unwrap().try_into().unwrap());
            w.staged.entry(id.to_string()).or_default().insert(n, r.body.clone());
            return Some((201, vec![], vec![]));
        }
        let Some(rest) = path.strip_prefix("/cs") else { return reply(404, json!({})) };
        match (r.method.as_str(), rest) {
            ("GET", "") => {
                w.calls.push("GET lista".into());
                let all: Vec<Value> = w
                    .slots
                    .iter()
                    .map(|(f, s)| {
                        let mut v = json!({ "fileName": f, "displayName": s.display, "size": 1234, "clientFileTime": "2026-12-01T10:00:00.000Z" });
                        if !w.no_etag {
                            v["etag"] = json!(format!("\"{}\"", s.etag));
                        }
                        v
                    })
                    .collect();
                let start: usize = r.q("continuationToken").and_then(|t| t.parse().ok()).unwrap_or(0);
                let size = if w.page == 0 { all.len().max(1) } else { w.page };
                let end = (start + size).min(all.len());
                let mut v = json!({ "blobs": all[start..end] });
                if end < all.len() {
                    v["pagingInfo"] = json!({ "continuationToken": end.to_string() });
                }
                reply(200, v)
            }
            ("PUT", "/lock") => {
                w.calls.push("PUT bloqueo".into());
                let ext = r.h("x-xbl-lock-ext").unwrap_or_default().to_string();
                w.lock_exts.push(ext.clone());
                if w.busy_locks > 0 {
                    w.busy_locks -= 1;
                    return reply(409, json!({ "code": 2019, "description": "The requested context is locked by another client" }));
                }
                w.lock = Some(ext);
                reply(200, json!({}))
            }
            ("DELETE", "/lock") => {
                w.calls.push("DELETE bloqueo".into());
                w.released.push(r.q("newSavesUploaded").unwrap_or_default().to_string());
                w.lock_exts.push(r.h("x-xbl-lock-ext").unwrap_or_default().to_string());
                if w.failing_releases > 0 {
                    w.failing_releases -= 1;
                    return reply(500, json!({}));
                }
                if w.lock.as_deref() == r.h("x-xbl-lock-ext") {
                    w.lock = None;
                    return Some((204, vec![], vec![]));
                }
                reply(404, json!({}))
            }
            ("POST", p) if p.starts_with("/atoms/") => {
                let id = p["/atoms/".len()..].to_string();
                if r.q("commit") == Some("true") {
                    w.calls.push("POST cerrar".into());
                    let v: Value = serde_json::from_slice(&r.body).unwrap();
                    let blocks = w.staged.remove(&id).unwrap_or_default();
                    let mut data = vec![];
                    for b in v["blockIds"].as_array().unwrap() {
                        let n = u32::from_le_bytes(base64::engine::general_purpose::STANDARD.decode(b.as_str().unwrap()).unwrap().try_into().unwrap());
                        data.extend_from_slice(&blocks[&n]);
                    }
                    assert_eq!(data.len() as u64, v["size"].as_u64().unwrap());
                    w.atoms.insert(id.clone(), data);
                    w.uploaded.insert(id);
                    if w.change_after_commit {
                        // the Xbox saves the slot while Ocaso uploads
                        w.change_after_commit = false;
                        for s in w.slots.values_mut() {
                            s.etag += 1;
                        }
                    }
                    return reply(200, json!({}));
                }
                w.calls.push("POST preparar".into());
                w.staged.insert(id.clone(), BTreeMap::new());
                reply(201, json!({ "blobUri": format!("http://127.0.0.1:{}/blob/{id}?sig=abc", w.port) }))
            }
            ("PUT", p) if p.starts_with("/savedgames/") => {
                w.calls.push("PUT cambiar".into());
                let im = r.h("if-match").unwrap_or_default().to_string();
                w.if_match.push(im.clone());
                assert!(w.lock.is_some() && w.lock.as_deref() == r.h("x-xbl-lock-ext"), "the slot is changed with the lock held");
                if let Some(s) = w.put_status {
                    return reply(s, json!({ "code": "x" }));
                }
                let name = format!("{},savedgame", &p["/savedgames/".len()..]);
                let key = w.slots.keys().find(|k| k.eq_ignore_ascii_case(&name)).cloned().unwrap();
                let slot = w.slots.get_mut(&key).unwrap();
                if im != format!("\"{}\"", slot.etag) {
                    return reply(412, json!({}));
                }
                let v: Value = serde_json::from_slice(&r.body).unwrap();
                slot.atoms = v["atoms"].as_array().unwrap().iter().map(|a| (a["name"].as_str().unwrap().to_string(), format!("{},binary", a["atom"].as_str().unwrap()))).collect();
                slot.etag += 1;
                slot.display = r.q("displayName").unwrap_or_default().to_string();
                if w.drop_put_answer {
                    return None;
                }
                reply(200, json!({}))
            }
            ("GET", p) => {
                let name = &p[1..];
                if let Some(id) = name.strip_suffix(",binary") {
                    w.calls.push("GET parte".into());
                    let id = id.to_uppercase();
                    let Some(mut d) = w.atoms.get(&id).cloned() else { return reply(404, json!({})) };
                    if w.corrupt_readback && w.uploaded.contains(&id) {
                        d[0] ^= 0xFF;
                    }
                    return Some((200, vec![], d));
                }
                w.calls.push("GET ranura".into());
                let Some(s) = w.slots.get(name).cloned() else { return reply(404, json!({})) };
                let m: serde_json::Map<String, Value> = s.atoms.iter().map(|(n, a)| (n.clone(), json!(a))).collect();
                Some((200, etag_of(w, &s), serde_json::to_vec(&json!({ "atoms": m })).unwrap()))
            }
            _ => reply(404, json!({})),
        }
    }

    fn serve(world: World) -> (u16, Arc<Mutex<World>>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let w = Arc::new(Mutex::new(World { port, ..world }));
        let w2 = w.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut s) = stream else { continue };
                let mut rd = BufReader::new(s.try_clone().unwrap());
                let mut line = String::new();
                if rd.read_line(&mut line).is_err() || line.is_empty() {
                    continue;
                }
                let mut it = line.split_whitespace();
                let method = it.next().unwrap_or_default().to_string();
                let target = it.next().unwrap_or_default().to_string();
                let mut headers = HashMap::new();
                loop {
                    let mut h = String::new();
                    rd.read_line(&mut h).unwrap();
                    let h = h.trim_end();
                    if h.is_empty() {
                        break;
                    }
                    if let Some((k, v)) = h.split_once(':') {
                        headers.insert(k.trim().to_lowercase(), v.trim().to_string());
                    }
                }
                let len: usize = headers.get("content-length").and_then(|l| l.parse().ok()).unwrap_or(0);
                let mut body = vec![0u8; len];
                rd.read_exact(&mut body).unwrap();
                let (path, qs) = target.split_once('?').unwrap_or((&target, ""));
                let query = qs.split('&').filter(|p| !p.is_empty()).map(|p| {
                    let (k, v) = p.split_once('=').unwrap_or((p, ""));
                    (unpct(k), unpct(v))
                }).collect();
                // Like Xbox: a write without Content-Length is refused before anything else.
                let unsized_write = matches!(method.as_str(), "PUT" | "POST" | "DELETE") && !headers.contains_key("content-length") && !headers.contains_key("transfer-encoding");
                let req = Req { method, path: unpct(path), query, headers, body };
                let ans = if unsized_write {
                    w2.lock().unwrap().calls.push(format!("411 {} {}", req.method, req.path));
                    reply(411, json!({}))
                } else {
                    handle(&mut w2.lock().unwrap(), &req)
                };
                if let Some((status, hs, body)) = ans {
                    let mut out = format!("HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n", body.len());
                    for (k, v) in hs {
                        out.push_str(&format!("{k}: {v}\r\n"));
                    }
                    out.push_str("\r\n");
                    let _ = s.write_all(out.as_bytes());
                    let _ = s.write_all(&body);
                    let _ = s.flush();
                }
                let _ = s.shutdown(std::net::Shutdown::Both);
            }
        });
        (port, w)
    }

    fn fake_cloud(port: u16, dir: &Path) -> Cloud {
        Cloud {
            c: reqwest::blocking::Client::builder().no_proxy().timeout(Duration::from_secs(20)).build().unwrap(),
            x: Xsts { auth: "XBL3.0 x=1;prueba".into(), xuid: "2535400000000001".into(), gamertag: "Prueba".into() },
            key: SigningKey::random(&mut p256::elliptic_curve::rand_core::OsRng),
            base: format!("http://127.0.0.1:{port}/cs"),
            pfn: "pfn".into(),
            lock: None,
            lock_file: lock_path(dir),
            app: None,
            blob_prefix: Some(format!("http://127.0.0.1:{port}/blob/")),
            block: 100,
            lock_waits: LOCK_WAITS.to_vec(),
            ms_per_s: 1,
            cancel: Box::leak(Box::new(AtomicBool::new(false))),
            log: RefCell::new(vec![]),
        }
    }

    /// A story save that passes every check of `check_save`.
    fn story(slot: &str, ts: u32, title: &str, fill: u8, body: usize) -> Vec<(String, Vec<u8>)> {
        let mut d = vec![fill; 0x170 + body];
        d[..0x170].fill(0);
        d[..4].copy_from_slice(b"ASAV");
        d[0x04..0x08].copy_from_slice(&2u32.to_le_bytes());
        d[0x08..0x0C].copy_from_slice(&1u32.to_le_bytes());
        d[0x10..0x14].copy_from_slice(&0x180u32.to_le_bytes());
        d[0x14..0x18].copy_from_slice(&0x170u32.to_le_bytes());
        d[0x20..0x28].copy_from_slice(&(ts as u64).to_le_bytes());
        for (i, u) in title.encode_utf16().enumerate() {
            d[0x28 + i * 2..0x2A + i * 2].copy_from_slice(&u.to_le_bytes());
        }
        d[0x128..0x128 + slot.len()].copy_from_slice(slot.as_bytes());
        let n = d.len() as u32;
        d[0x168..0x16C].copy_from_slice(&n.to_le_bytes());
        let c = crate::ps5::header_checksum(&d);
        d[0x160..0x164].copy_from_slice(&c.to_le_bytes());
        let h = crate::ps5::header_file(&d);
        vec![(DATA.into(), d), (HEADER.into(), h)]
    }

    /// A cloud with SARC0003 (an old save), the profile and the settings.
    fn world() -> World {
        let mut w = World::default();
        let mut n = 0;
        for (file, parts) in [
            ("SARC0003,savedgame", story("SARC0003", 1_700_000_000, "Vieja", 1, 250)),
            ("Player,savedgame", vec![("Data".to_string(), vec![9u8; 40])]),
            ("SettingsProfileSettings,savedgame", vec![("Data".to_string(), vec![8u8; 30])]),
            ("SARC0015,savedgame", story("SARC0015", 1_700_000_500, "(Autoguardado) Uno", 2, 120)),
        ] {
            let mut atoms = vec![];
            for (name, data) in parts {
                n += 1;
                let id = format!("0000000{n}-AAAA-4BBB-8CCC-000000000000");
                w.atoms.insert(id.clone(), data);
                atoms.push((name, format!("{id},binary")));
            }
            w.slots.insert(file.into(), FakeSlot { display: file.split(',').next().unwrap().into(), etag: 1, atoms });
        }
        w
    }

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ocaso-xbox-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn slot_bytes(w: &World, file: &str, part: &str) -> Vec<u8> {
        let s = &w.slots[file];
        let (_, a) = s.atoms.iter().find(|(n, _)| n == part).unwrap();
        w.atoms[&atom_id(a)].clone()
    }

    fn quiet(_: u64, _: u64, _: &str) {}

    #[test]
    fn uploads_in_order_with_the_lock_and_records_it() {
        let dir = temp("ok");
        let (port, w) = serve(world());
        let mut cloud = fake_cloud(port, &dir);
        let new = story("SARC0003", 1_790_000_000, "Nueva", 7, 1000);
        let old_data = slot_bytes(&w.lock().unwrap(), "SARC0003,savedgame", DATA);
        let msg = run(&mut cloud, &records_dir(&dir), "SARC0003", &new, &dir.join("copia"), None, &quiet).unwrap();
        assert!(msg.contains("«Nueva» ya está en la nube de Prueba") && msg.contains("La copia"), "{msg}");
        let w = w.lock().unwrap();
        // lock, copy, upload, check again, switch, read back, release
        let calls: Vec<&str> = w.calls.iter().map(|s| s.as_str()).filter(|c| *c != "PUT bloque").collect();
        assert_eq!(
            calls,
            [
                "GET lista", "PUT bloqueo", "GET ranura", "GET parte", "GET parte", "GET ranura", "POST preparar", "POST cerrar", "POST preparar", "POST cerrar",
                "GET ranura", "PUT cambiar", "GET ranura", "GET parte", "GET parte", "DELETE bloqueo"
            ]
        );
        assert!(w.calls.iter().filter(|c| *c == "PUT bloque").count() >= 11, "the data goes in several blocks");
        assert_eq!(w.if_match, ["\"1\""]);
        assert_eq!(w.released, ["true"]);
        assert!(w.lock.is_none());
        assert_eq!(slot_bytes(&w, "SARC0003,savedgame", DATA), new[0].1);
        assert_eq!(slot_bytes(&w, "SARC0003,savedgame", HEADER), new[1].1);
        // the copy of the slot as it was
        let copy = dir.join("copia").join("SARC0003");
        assert_eq!(std::fs::read(copy.join(DATA)).unwrap(), old_data);
        let info: Value = serde_json::from_slice(&std::fs::read(copy.join("copia.json")).unwrap()).unwrap();
        assert_eq!(info["etag"], "\"1\"");
        assert_eq!(info["titulo"], "Vieja");
        assert!(copy.join("manifiesto.json").is_file());
        assert!(!lock_path(&dir).exists(), "the lock was given back, so it isn't remembered");
        let rec = entries(&records_dir(&dir));
        assert_eq!(rec.len(), 1);
        assert_eq!(rec[0].resultado, "subida");
        assert_eq!(rec[0].titulo, "Nueva");
        assert_eq!(rec[0].antes_titulo, "Vieja");
        assert!(rec[0].http.iter().any(|h| h == "cambiar 200"));
        let line = std::fs::read_to_string(records_dir(&dir).join("subidas.jsonl")).unwrap();
        assert!(!line.contains("XBL3.0") && !line.contains("prueba"), "no token in the record");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_slot_changed_meanwhile_is_left_alone() {
        let dir = temp("cambia");
        let mut wd = world();
        wd.change_after_commit = true;
        let (port, w) = serve(wd);
        let mut cloud = fake_cloud(port, &dir);
        let before = slot_bytes(&w.lock().unwrap(), "SARC0003,savedgame", DATA);
        let e = run(&mut cloud, &records_dir(&dir), "SARC0003", &story("SARC0003", 1_790_000_000, "Nueva", 7, 300), &dir.join("copia"), None, &quiet).unwrap_err();
        assert!(e.contains("cambió en la nube") && e.contains("No se ha cambiado nada") && e.contains("La copia"), "{e}");
        let w = w.lock().unwrap();
        assert!(!w.calls.iter().any(|c| c == "PUT cambiar"));
        assert_eq!(w.released, ["false"]);
        assert!(w.lock.is_none());
        assert_eq!(slot_bytes(&w, "SARC0003,savedgame", DATA), before);
        assert_eq!(entries(&records_dir(&dir))[0].resultado, "sin-cambios");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_refused_switch_says_the_cloud_is_as_it_was() {
        let dir = temp("412");
        let mut wd = world();
        wd.put_status = Some(412);
        let (port, w) = serve(wd);
        let mut cloud = fake_cloud(port, &dir);
        let e = run(&mut cloud, &records_dir(&dir), "SARC0003", &story("SARC0003", 1_790_000_000, "Nueva", 7, 300), &dir.join("copia"), None, &quiet).unwrap_err();
        assert!(e.contains("HTTP 412") && e.contains("Tu nube sigue como estaba"), "{e}");
        let w = w.lock().unwrap();
        assert_eq!(w.released, ["true"], "the switch was attempted: released saying so");
        assert!(w.lock.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_lost_answer_is_checked_in_the_cloud() {
        let dir = temp("perdida");
        let mut wd = world();
        wd.drop_put_answer = true;
        let (port, w) = serve(wd);
        let mut cloud = fake_cloud(port, &dir);
        let new = story("SARC0003", 1_790_000_000, "Nueva", 7, 300);
        let msg = run(&mut cloud, &records_dir(&dir), "SARC0003", &new, &dir.join("copia"), None, &quiet).unwrap();
        assert!(msg.contains("ya está en la nube"), "{msg}");
        let w = w.lock().unwrap();
        assert_eq!(w.released, ["true"]);
        assert_eq!(slot_bytes(&w, "SARC0003,savedgame", DATA), new[0].1);
        let rec = entries(&records_dir(&dir));
        assert_eq!(rec[0].resultado, "subida");
        assert!(rec[0].aviso.contains("se perdió"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_bad_read_back_says_the_new_save_is_there() {
        let dir = temp("mal");
        let mut wd = world();
        wd.corrupt_readback = true;
        let (port, w) = serve(wd);
        let mut cloud = fake_cloud(port, &dir);
        let e = run(&mut cloud, &records_dir(&dir), "SARC0003", &story("SARC0003", 1_790_000_000, "Nueva", 7, 300), &dir.join("copia"), None, &quiet).unwrap_err();
        assert!(e.contains("no coincide") && e.contains("ya tiene la partida nueva") && e.contains("La copia"), "{e}");
        assert_eq!(w.lock().unwrap().released, ["true"]);
        let rec = entries(&records_dir(&dir));
        assert_eq!(rec[0].resultado, "cambiada-sin-comprobar");
        assert!(!rec[0].atomos_despues.is_empty(), "it can still be undone");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn waits_for_the_lock_and_can_be_cancelled() {
        let dir = temp("espera");
        let mut wd = world();
        wd.busy_locks = 2;
        let (port, w) = serve(wd);
        let mut cloud = fake_cloud(port, &dir);
        let seen = RefCell::new(vec![]);
        let msg = run(&mut cloud, &records_dir(&dir), "SARC0003", &story("SARC0003", 1_790_000_000, "Nueva", 7, 300), &dir.join("copia"), None, &|_: u64, _: u64, s: &str| seen.borrow_mut().push(s.to_string())).unwrap();
        assert!(msg.contains("ya está en la nube"));
        assert!(seen.borrow().iter().any(|s| s.starts_with("la nube está ocupada por otro dispositivo: espero 30 s (intento 1 de 4)")));
        {
            let w = w.lock().unwrap();
            assert_eq!(w.calls.iter().filter(|c| *c == "PUT bloqueo").count(), 3);
            let exts: HashSet<&String> = w.lock_exts.iter().collect();
            assert_eq!(exts.len(), 1, "the same lock id every time");
        }
        // busy for good: the waits run out
        w.lock().unwrap().busy_locks = 10;
        let e = run(&mut cloud, &records_dir(&dir), "SARC0003", &story("SARC0003", 1_790_000_001, "Otra", 5, 300), &dir.join("copia2"), None, &quiet).unwrap_err();
        assert!(e.contains("bloqueada por otro dispositivo") && e.contains("No se ha cambiado nada"), "{e}");
        // cancelled while it waits: nothing more is asked
        w.lock().unwrap().calls.clear();
        cloud.cancel.store(true, Ordering::SeqCst);
        let e = run(&mut cloud, &records_dir(&dir), "SARC0003", &story("SARC0003", 1_790_000_001, "Otra", 5, 300), &dir.join("copia3"), None, &quiet).unwrap_err();
        assert!(e.starts_with("cancelado. No se ha cambiado nada"), "{e}");
        let w = w.lock().unwrap();
        assert!(!w.calls.iter().any(|c| c == "PUT bloqueo" || c == "PUT cambiar"), "{:?}", w.calls);
        assert!(w.lock.is_none());
        assert!(!lock_path(&dir).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_lock_not_given_back_is_remembered_and_given_back_next_time() {
        let dir = temp("cerrojo");
        let mut wd = world();
        wd.failing_releases = 2;
        let (port, w) = serve(wd);
        let mut cloud = fake_cloud(port, &dir);
        let msg = run(&mut cloud, &records_dir(&dir), "SARC0003", &story("SARC0003", 1_790_000_000, "Nueva", 7, 300), &dir.join("copia"), None, &quiet).unwrap();
        assert!(msg.contains("No se pudo soltar el bloqueo"), "{msg}");
        let held = cloud.remembered().expect("the lock id stays on disk");
        assert!(held.uploaded);
        let ext = held.ext.clone();
        // the next run gives it back first (saying a save went up), then locks again with that id
        w.lock().unwrap().calls.clear();
        let mut cloud2 = fake_cloud(port, &dir);
        run(&mut cloud2, &records_dir(&dir), "SARC0003", &story("SARC0003", 1_790_000_100, "Otra", 5, 300), &dir.join("copia2"), None, &quiet).unwrap();
        let w = w.lock().unwrap();
        assert_eq!(w.calls[0], "DELETE bloqueo");
        assert_eq!(w.released[2], "true");
        assert_eq!(w.lock_exts[w.lock_exts.len() - 3], ext, "the leftover is released with its own id");
        assert!(!lock_path(&dir).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn without_a_version_nothing_goes_up() {
        let dir = temp("etag");
        let mut wd = world();
        wd.no_etag = true;
        let (port, w) = serve(wd);
        let mut cloud = fake_cloud(port, &dir);
        let e = run(&mut cloud, &records_dir(&dir), "SARC0003", &story("SARC0003", 1_790_000_000, "Nueva", 7, 300), &dir.join("copia"), None, &quiet).unwrap_err();
        assert!(e.contains("ETag") && e.contains("No se ha cambiado nada"), "{e}");
        let w = w.lock().unwrap();
        assert!(!w.calls.iter().any(|c| c == "POST preparar" || c == "PUT cambiar"));
        assert_eq!(w.released, ["false"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_story_slots_and_pages_are_read() {
        let dir = temp("lista");
        let mut wd = world();
        wd.page = 1;
        let (port, _w) = serve(wd);
        let cloud = fake_cloud(port, &dir);
        let slots = list_slots(&cloud).unwrap();
        let names: Vec<&str> = slots.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["SARC0003", "SARC0015"]);
        assert_eq!(slots[0].title, "Vieja");
        assert_eq!(slots[0].saved, 1_700_000_000);
        assert_eq!(slots[1].label, "Autoguardado");
        assert_eq!(slots[0].client_file_time, "2026-12-01T10:00:00.000Z");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saves_that_cant_go_up_are_refused_before_any_request() {
        let dir = temp("rechazo");
        let (port, w) = serve(world());
        let mut cloud = fake_cloud(port, &dir);
        let good = story("SARC0003", 1_790_000_000, "Nueva", 7, 300);
        assert!(check_save(&good).problems.is_empty());
        assert_eq!(check_save(&good).slot, "SARC0003");
        // the profile is never a target
        let e = run(&mut cloud, &records_dir(&dir), "Player", &good, &dir.join("c"), None, &quiet).unwrap_err();
        assert!(e.contains("no es una ranura de historia"), "{e}");
        // a save of slot 4 only goes to slot 4
        let e = run(&mut cloud, &records_dir(&dir), "SARC0015", &good, &dir.join("c"), None, &quiet).unwrap_err();
        assert!(e.contains("solo puede ir a esa ranura"), "{e}");
        // a PS5 save, a damaged one, a header of another save
        let mut ps5 = good.clone();
        ps5[0].1[0x04] = 1;
        assert!(check_save(&ps5).problems.iter().any(|p| p.contains("formato 1")));
        let mut broken = good.clone();
        broken[0].1[0x30] ^= 0x55;
        assert!(check_save(&broken).problems.iter().any(|p| p.contains("no cuadra")));
        let mut other = good.clone();
        other[1].1 = story("SARC0003", 1_790_000_009, "Otra", 7, 300)[1].1.clone();
        assert!(check_save(&other).problems.iter().any(|p| p.contains("no corresponde")));
        let mut kind = good.clone();
        kind[0].1[0x08] = 2;
        assert!(check_save(&kind).problems.iter().any(|p| p.contains("tipo 2")));
        assert!(check_save(&[good[0].clone()]).problems.iter().any(|p| p.contains("sus dos partes")));
        assert!(w.lock().unwrap().calls.is_empty(), "no request for a save that can't go up");
        assert_eq!(entries(&records_dir(&dir)).iter().filter(|e| e.resultado == "rechazada").count(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_last_upload_can_be_undone_while_the_slot_is_unchanged() {
        let dir = temp("deshacer");
        let (port, w) = serve(world());
        let mut cloud = fake_cloud(port, &dir);
        let old = slot_bytes(&w.lock().unwrap(), "SARC0003,savedgame", DATA);
        let records = records_dir(&dir);
        run(&mut cloud, &records, "SARC0003", &story("SARC0003", 1_790_000_000, "Nueva", 7, 300), &dir.join("c1"), None, &quiet).unwrap();
        let info = last_undoable(&records, "Prueba").unwrap();
        assert_eq!(info.antes_titulo, "Vieja");
        let msg = run_undo(&mut cloud, &records, &dir.join("c2"), &quiet).unwrap();
        assert!(msg.starts_with("Deshecho: la Ranura 4 vuelve a tener «Vieja»"), "{msg}");
        assert_eq!(slot_bytes(&w.lock().unwrap(), "SARC0003,savedgame", DATA), old);
        assert!(last_undoable(&records, "Prueba").is_none(), "already undone");
        assert!(run_undo(&mut cloud, &records, &dir.join("c3"), &quiet).is_err());
        // played on the Xbox after an upload: undoing it would lose that
        run(&mut cloud, &records, "SARC0003", &story("SARC0003", 1_790_000_200, "Tercera", 3, 300), &dir.join("c4"), None, &quiet).unwrap();
        {
            let mut w = w.lock().unwrap();
            let s = w.slots.get_mut("SARC0003,savedgame").unwrap();
            s.atoms[0].1 = "0000000F-AAAA-4BBB-8CCC-000000000000,binary".into();
            s.etag += 1;
        }
        let e = run_undo(&mut cloud, &records, &dir.join("c5"), &quiet).unwrap_err();
        assert!(e.contains("ha cambiado desde aquella subida") && e.contains("No se ha cambiado nada"), "{e}");
        assert!(w.lock().unwrap().lock.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
