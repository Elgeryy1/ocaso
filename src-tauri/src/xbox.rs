//! The game's Xbox cloud saves, downloaded by Ocaso itself.
//!
//! The way it works was documented by xbox-cloud-save-downloader (github.com/ardax12, MIT):
//! 1. Microsoft sign-in with a device code: the player opens microsoft.com/link, types the code
//!    and signs in there. Ocaso never sees the password.
//! 2. That Microsoft token becomes Xbox Live tokens (device, user, XSTS). These requests carry a
//!    proof-of-possession signature made with a P-256 key kept on this PC.
//! 3. Title Hub gives the game's storage id (SCID) and package name; Connected Storage lists the
//!    save containers and each one's parts, which are downloaded with GET only.
//! 4. Beta: `upload` replaces one slot that already exists in the cloud (see below), after
//!    downloading every save of the account as the way back.
//!
//! The result is a folder per container holding "Save Game Data" and "Save Game Header", which
//! transfer.rs already reads like any other source.

use crate::util::{err, Res};
use base64::Engine;
use p256::ecdsa::{signature::Signer, Signature, SigningKey};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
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
    let list = get(&c, &x, &base, "107", pfn.as_deref())?;
    let status = list.status().as_u16();
    let v: Value = list.json().unwrap_or(Value::Null);
    if status == 404 {
        return Err(if title.is_none() { "esa cuenta no ha jugado al juego en Xbox".into() } else { "tu Xbox no tiene partidas del juego en la nube. En la consola, guarda, cierra el juego y espera un par de minutos".into() });
    }
    if status != 200 {
        return Err(format!("Xbox no dejó ver tus partidas (HTTP {status}{})", v["description"].as_str().map(|d| format!(": {d}")).unwrap_or_default()));
    }
    let blobs: Vec<String> = v["blobs"].as_array().into_iter().flatten().filter_map(|b| b["fileName"].as_str().map(|s| s.to_string())).collect();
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
//   1. PUT  {base}/lock?friendlyName=..   (x-xbl-lock-ver: 1, x-xbl-lock-ext: our own lock id)
//   2. per part: POST {base}/atoms/{GUID} {"size": n} -> an Azure blob address; PUT the bytes there
//      in blocks; POST {base}/atoms/{GUID}?commit=true {"blockIds": [...], "size": n}
//   3. PUT  {base}/savedgames/{slot}?clientFileTime=..&displayName=..  with If-Match: the slot's
//      ETag, body {"atoms": [{"name": part, "atom": GUID}]}: the slot switches to the new parts
//      at once, and only if nobody changed it since Ocaso read it
//   4. read the slot back and compare every byte; DELETE {base}/lock?newSavesUploaded=true.
// Only a slot that already exists in the cloud is replaced (the game made it, Ocaso never invents
// one), and every save of the account is downloaded first as the way back.

/// The title's storage, signed in, for writing.
struct Cloud {
    c: reqwest::blocking::Client,
    x: Xsts,
    key: SigningKey,
    base: String,
    pfn: String,
    lock: Option<String>,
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
    fn open(dir: &Path) -> Res<Cloud> {
        let c = http()?;
        let (x, key) = signed_in_with_key(&c, dir)?;
        let hub: Value = get(&c, &x, &format!("https://titlehub.xboxlive.com/users/xuid({})/titles/titlehistory/decoration/scid,detail", x.xuid), "2", None)?.json().unwrap_or(Value::Null);
        let pfn = hub["titles"]
            .as_array()
            .and_then(|t| t.iter().find(|t| t["serviceConfigId"].as_str().is_some_and(|s| s.eq_ignore_ascii_case(SCID)) && t["pfn"].as_str().is_some()))
            .and_then(|t| t["pfn"].as_str())
            .unwrap_or(FALLBACK_PFN)
            .to_string();
        let base = format!("{STORAGE}/users/xuid({})/scids/{SCID}", x.xuid);
        Ok(Cloud { c, x, key, base, pfn, lock: None })
    }

    /// One signed request to the title's storage. `suffix` goes after the base address.
    fn call(&self, method: &str, suffix: &str, body: Option<&Value>, extra: &[(&str, &str)]) -> Res<reqwest::blocking::Response> {
        let url = format!("{}{suffix}", self.base);
        let bytes = body.map(|b| serde_json::to_vec(b).unwrap()).unwrap_or_default();
        let m = reqwest::Method::from_bytes(method.as_bytes()).unwrap();
        for attempt in 0..4 {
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
            }
            for (k, v) in extra {
                rq = rq.header(*k, *v);
            }
            let r = rq.send().map_err(err("conectar con Xbox"))?;
            if r.status().as_u16() == 429 && attempt < 3 {
                std::thread::sleep(Duration::from_secs(2 << attempt));
                continue;
            }
            return Ok(r);
        }
        unreachable!()
    }

    fn ok(r: reqwest::blocking::Response, what: &str) -> Res<reqwest::blocking::Response> {
        if r.status().is_success() {
            return Ok(r);
        }
        let s = r.status();
        let v: Value = r.json().unwrap_or(Value::Null);
        Err(match s.as_u16() {
            401 | 403 => format!("Xbox no deja a Ocaso escribir en tu nube ({what}, HTTP {s}): no se ha cambiado nada"),
            409 | 412 => format!("la partida cambió en la nube mientras tanto ({what}): no se ha cambiado nada. Vuelve a intentarlo"),
            _ => format!("Xbox respondió {s} al {what}{}", v["description"].as_str().map(|d| format!(": {d}")).unwrap_or_default()),
        })
    }

    fn take_lock(&mut self) -> Res<()> {
        let mut id = [0u8; 16];
        p256::elliptic_curve::rand_core::RngCore::fill_bytes(&mut p256::elliptic_curve::rand_core::OsRng, &mut id);
        self.lock = Some(base64::engine::general_purpose::STANDARD.encode(id));
        let r = self.call("PUT", "/lock?friendlyName=Ocaso", None, &[("x-xbl-lock-ver", "1")])?;
        if r.status().as_u16() == 409 {
            self.lock = None;
            return Err("la nube está ocupada por otro dispositivo (¿el juego abierto en la Xbox?). Guarda, cierra el juego en la consola y vuelve a intentarlo".into());
        }
        if !r.status().is_success() {
            self.lock = None;
        }
        Self::ok(r, "bloqueo").map(|_| ())
    }

    fn release_lock(&mut self, uploaded: bool) {
        if self.lock.is_some() {
            let _ = self.call("DELETE", &format!("/lock?newSavesUploaded={uploaded}"), None, &[]);
            self.lock = None;
        }
    }

    /// The slot's parts (name -> atom id) and its version tag.
    fn manifest(&self, file_name: &str) -> Res<(Vec<(String, String)>, String)> {
        let r = Self::ok(self.call("GET", &format!("/{}", enc(file_name)), None, &[])?, "leer la ranura")?;
        let etag = r.headers().get("etag").and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
        let v: Value = r.json().map_err(err("leer la ranura"))?;
        let mut parts: Vec<(String, String)> = v["atoms"].as_object().into_iter().flatten().filter_map(|(k, a)| a.as_str().map(|a| (k.clone(), a.to_string()))).collect();
        parts.sort();
        Ok((parts, etag))
    }

    /// Sends one part as a new atom; returns its id.
    fn put_atom(&self, data: &[u8], progress: &impl Fn(u64, u64, &str)) -> Res<String> {
        let id = guid();
        let v: Value = Self::ok(self.call("POST", &format!("/atoms/{id}"), Some(&json!({ "size": data.len() })), &[])?, "preparar la subida")?.json().map_err(err("leer la respuesta de Xbox"))?;
        let uri = v["blobUri"].as_str().or(v["BlobUri"].as_str()).ok_or("Xbox no dio dónde subir")?.to_string();
        let u: reqwest::Url = uri.parse().map_err(err("leer la dirección de subida"))?;
        if u.scheme() != "https" || !u.host_str().is_some_and(|h| h.ends_with(".blob.core.windows.net")) {
            return Err("Xbox dio una dirección de subida que no es de Microsoft: no se envía nada".into());
        }
        const BLOCK: usize = 4 * 1024 * 1024;
        let mut ids = vec![];
        for (i, chunk) in data.chunks(BLOCK).enumerate() {
            let bid = base64::engine::general_purpose::STANDARD.encode((i as u32).to_le_bytes());
            let url = format!("{uri}&comp=block&blockid={}", enc(&bid));
            let r = self.c.put(&url).header("x-ms-blob-type", "BlockBlob").header("Content-Type", "application/octet-stream").body(chunk.to_vec()).send().map_err(err("subir"))?;
            if !r.status().is_success() {
                return Err(format!("no se pudo subir un trozo (HTTP {})", r.status()));
            }
            ids.push(bid);
            progress((i * BLOCK + chunk.len()) as u64, data.len() as u64, "subiendo");
        }
        Self::ok(self.call("POST", &format!("/atoms/{id}?commit=true"), Some(&json!({ "blockIds": ids, "size": data.len() })), &[])?, "cerrar la subida")?;
        Ok(id)
    }

    fn read_atom(&self, atom: &str) -> Res<Vec<u8>> {
        let r = Self::ok(self.call("GET", &format!("/{}", enc(atom)), None, &[])?, "comprobar")?;
        Ok(r.bytes().map_err(err("comprobar"))?.to_vec())
    }
}

#[derive(Serialize, Clone)]
pub struct CloudSlot {
    /// "SARC0003"
    pub name: String,
    pub display: String,
}

/// The save slots the cloud has now (only these can be replaced).
pub fn cloud_slots(dir: &Path) -> Res<(String, Vec<CloudSlot>)> {
    let cloud = Cloud::open(dir)?;
    let r = cloud.call("GET", "", None, &[])?;
    if r.status().as_u16() == 404 {
        return Ok((cloud.x.gamertag.clone(), vec![]));
    }
    let v: Value = Cloud::ok(r, "ver tus partidas")?.json().map_err(err("leer la lista de partidas"))?;
    let slots = v["blobs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|b| {
            let f = b["fileName"].as_str()?;
            let name = f.strip_suffix(",savedgame").or_else(|| f.strip_suffix(",savedGame"))?.to_string();
            Some(CloudSlot { display: b["displayName"].as_str().unwrap_or(&name).to_string(), name })
        })
        .collect();
    Ok((cloud.x.gamertag.clone(), slots))
}

/// Replaces cloud slot `slot` with `parts` ("Save Game Data", "Save Game Header"). Every save of
/// the account is downloaded into `backup` first. Returns a line for the player.
pub fn upload(dir: &Path, slot: &str, parts: &[(String, Vec<u8>)], backup: &Path, progress: impl Fn(u64, u64, &str)) -> Res<String> {
    if !slot.chars().all(|c| c.is_ascii_alphanumeric()) || slot.is_empty() {
        return Err("ranura no válida".into());
    }
    // 1. The way back: every save of this account as it is now.
    progress(0, 0, "guardando una copia de tu nube");
    download(dir, backup, |_, _, _| ())?;
    let mut cloud = Cloud::open(dir)?;
    let list: Value = Cloud::ok(cloud.call("GET", "", None, &[])?, "ver tus partidas")?.json().map_err(err("leer la lista de partidas"))?;
    let entry = list["blobs"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|b| b["fileName"].as_str().is_some_and(|f| f.eq_ignore_ascii_case(&format!("{slot},savedgame"))))
        .cloned()
        .ok_or_else(|| format!("en la nube no hay ranura {slot}: Ocaso solo sustituye ranuras que ya existen. Guarda una vez en esa ranura desde la Xbox"))?;
    let file_name = entry["fileName"].as_str().unwrap().to_string();
    let display = entry["displayName"].as_str().unwrap_or(slot).to_string();
    progress(0, 0, "bloqueando tu nube");
    cloud.take_lock()?;
    let switched = std::cell::Cell::new(false);
    let result = (|| -> Res<String> {
        let (before, etag) = cloud.manifest(&file_name)?;
        let names: Vec<&str> = before.iter().map(|(n, _)| n.as_str()).collect();
        for (n, _) in parts {
            if !names.contains(&n.as_str()) {
                return Err(format!("la ranura de la nube no tiene «{n}»: no se sube"));
            }
        }
        // 2. The new parts, each as a new atom (the old ones stay until the slot points away).
        let mut new = vec![];
        for (n, data) in parts {
            progress(0, data.len() as u64, &format!("subiendo {n}"));
            let id = cloud.put_atom(data, &progress)?;
            new.push((n.clone(), id, data));
        }
        // 3. Switch the slot, only if it is still as read.
        let (again, etag2) = cloud.manifest(&file_name)?;
        if again != before || (!etag2.is_empty() && etag2 != etag) {
            return Err("la partida cambió en la nube mientras se subía: no se ha cambiado nada".into());
        }
        let atoms: Vec<Value> = before
            .iter()
            .map(|(n, old)| {
                let id = new.iter().find(|(m, _, _)| m == n).map(|(_, id, _)| id.clone()).unwrap_or_else(|| old.split(',').next().unwrap_or(old).to_string());
                json!({ "name": n, "atom": id })
            })
            .collect();
        let when = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string();
        let q = format!("/savedgames/{}?clientFileTime={}&displayName={}", enc(slot), enc(&when), enc(&display));
        let r = cloud.call("PUT", &q, Some(&json!({ "atoms": atoms })), &[("If-Match", &etag)])?;
        Cloud::ok(r, "cambiar la ranura")?;
        switched.set(true);
        // 4. Read it back: the slot points at the new parts and they are byte for byte ours.
        progress(0, 0, "comprobando la nube");
        let (after, _) = cloud.manifest(&file_name)?;
        for (n, id, data) in &new {
            let atom = after.iter().find(|(m, _)| m == n).map(|(_, a)| a.clone()).ok_or("la nube no tiene la parte nueva")?;
            if !atom.to_uppercase().starts_with(id.as_str()) {
                return Err(format!("la ranura no apunta a lo subido ({n})"));
            }
            if &cloud.read_atom(&atom)? != *data {
                return Err(format!("lo que hay en la nube no coincide con lo subido ({n})"));
            }
        }
        Ok(format!("Subida a la nube de {} en la ranura {display}. Abre el juego en la Xbox con esa cuenta para verla.", cloud.x.gamertag))
    })();
    cloud.release_lock(result.is_ok() || switched.get());
    result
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
}
