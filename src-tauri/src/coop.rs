//! Online co-op (2 players) through the larp-gta6-coop mod, built from source and shipped with
//! the launcher. The launcher only places the mod and its coop.ini for co-op sessions, under the
//! profile's own data-coop folder; historia and sandbox never load it.

use crate::util::{err, Paths, Profile, Res};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;

pub const DEFAULT_PORT: u16 = 27960;
pub const DLL: &str = "coop_mod.dll";
pub const INI: &str = "coop.ini";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct CoopConfig {
    /// "host" (the others join this PC) or "join".
    pub role: String,
    pub name: String,
    /// For joiners: the host's address, ip:port.
    pub host: String,
    pub port: u16,
    /// Shared secret of the session: the host makes it, the invite carries it.
    pub token: String,
    pub upnp: bool,
}

impl Default for CoopConfig {
    fn default() -> Self {
        CoopConfig { role: "host".into(), name: "Jugador".into(), host: String::new(), port: DEFAULT_PORT, token: new_token(), upnp: true }
    }
}

pub fn new_token() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut h = Sha256::new();
    let mut r = RandomState::new().build_hasher();
    r.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    h.update(r.finish().to_le_bytes());
    h.update(RandomState::new().build_hasher().finish().to_le_bytes());
    h.update(std::process::id().to_le_bytes());
    let d = h.finalize();
    d[..8].iter().map(|b| format!("{b:02x}")).collect()
}

fn valid_token(t: &str) -> bool {
    (4..=64).contains(&t.len()) && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn valid_name(n: &str) -> bool {
    !n.trim().is_empty() && n.chars().count() <= 24 && n.chars().all(|c| c.is_alphanumeric() || c == ' ' || c == '_' || c == '-')
}

/// host:port, where host is an IPv4 address or a plain host name.
fn valid_addr(a: &str) -> bool {
    let Some((h, p)) = a.rsplit_once(':') else { return false };
    !h.is_empty()
        && h.len() <= 253
        && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        && p.parse::<u16>().map(|p| p > 0).unwrap_or(false)
}

/// Reads an invite as the mod writes it: "ip:port | token".
pub fn parse_invite(s: &str) -> Res<(String, String)> {
    let (addr, token) = s.split_once('|').ok_or("la invitación es «ip:puerto | código»")?;
    let (addr, token) = (addr.trim(), token.trim());
    if !valid_addr(addr) {
        return Err(format!("la dirección «{addr}» no es ip:puerto"));
    }
    if !valid_token(token) {
        return Err("el código de la invitación no es válido".into());
    }
    Ok((addr.to_string(), token.to_string()))
}

pub fn check(c: &CoopConfig) -> Res<()> {
    if c.role != "host" && c.role != "join" {
        return Err("el papel es anfitrión o unirse".into());
    }
    if !valid_name(&c.name) {
        return Err("el nombre lleva de 1 a 24 letras, números, espacios, - o _".into());
    }
    if !valid_token(&c.token) {
        return Err("el código de la partida no es válido".into());
    }
    if c.port == 0 {
        return Err("el puerto no es válido".into());
    }
    if c.role == "join" && !valid_addr(&c.host) {
        return Err("pega la invitación del anfitrión antes de unirte".into());
    }
    Ok(())
}

fn ini_text(c: &CoopConfig) -> String {
    let host = if c.role == "join" { c.host.clone() } else { format!("127.0.0.1:{}", c.port) };
    format!(
        "; Escrito por Ocaso para la sesión co-op. Se rehace en cada partida.\r\n\
         ; Insert abre el menú co-op dentro del juego.\r\n\
         [coop]\r\n\
         role = {}\r\n\
         host = {}\r\n\
         listen_port = {}\r\n\
         token = {}\r\n\
         upnp = {}\r\n\
         auto_connect = on\r\n\
         show_hud_badge = on\r\n\
         debug_overlay = off\r\n\
         sync_host_save = on\r\n\
         player_name = {}\r\n\
         log_level = info\r\n",
        c.role,
        host,
        c.port,
        c.token,
        if c.upnp && c.role == "host" { "on" } else { "off" },
        c.name.trim()
    )
}

/// Puts the mod and its settings in Larp\mods, after mods::sync, and returns what it placed
/// (relative to Larp\mods) so the next sync takes them out again.
pub fn place(paths: &Paths, resources: &Path, c: &CoopConfig) -> Res<Vec<String>> {
    check(c)?;
    let src = resources.join(DLL);
    if !src.is_file() {
        return Err("no tienes el mod co-op: en Co-op, pulsa «añadir el mod co-op» y elige coop_mod.dll y coop-bot.exe".into());
    }
    let folder = paths.root.join("mods");
    fs::create_dir_all(&folder).map_err(err("crear Larp\\mods"))?;
    fs::copy(&src, folder.join(DLL)).map_err(err("colocar el mod co-op"))?;
    fs::write(folder.join(INI), ini_text(c)).map_err(err("escribir coop.ini"))?;
    Ok(vec![DLL.to_string(), INI.to_string()])
}

/// Before a joiner starts: asks the host's game for its story save (the host must already be in
/// game) and installs it in data-coop. The joiner's saves are backed up first.
pub fn fetch_host_save(paths: &Paths, resources: &Path, c: &CoopConfig, keep: u32) -> Res<String> {
    check(c)?;
    let bot = resources.join("coop-bot.exe");
    if !bot.is_file() {
        return Err("falta coop-bot.exe: en Co-op, pulsa «añadir el mod co-op» y elígelo".into());
    }
    crate::saves::backup(paths, Profile::Coop, "antes-de-recibir-partida", false, keep)?;
    let data = paths.data_dir(Profile::Coop);
    let mut cmd = std::process::Command::new(&bot);
    cmd.arg("--fetch-host-save")
        .arg("--target")
        .arg(&c.host)
        .arg("--data-dir")
        .arg(&data)
        .arg("--token")
        .arg(&c.token)
        .arg("--backup-dir")
        .arg(data.join("host-backups"))
        .arg("--keep-backups")
        .arg("3")
        .arg("--wait")
        .arg("45");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().map_err(err("pedir la partida al anfitrión"))?;
    let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    if out.status.success() {
        Ok("partida del anfitrión recibida".into())
    } else {
        if text.contains("invalid session token") {
            return Err("el anfitrión ha rechazado el código: pídele la invitación otra vez".into());
        }
        if text.contains("Could not resolve") {
            return Err(format!("no se encuentra la dirección {}", c.host));
        }
        Err("el anfitrión no ha contestado: tiene que estar ya dentro del juego en co-op, con el puerto abierto".into())
    }
}

fn bot(resources: &Path) -> Res<std::process::Command> {
    let bot = resources.join("coop-bot.exe");
    if !bot.is_file() {
        return Err("falta coop-bot.exe: en Co-op, pulsa «añadir el mod co-op» y elígelo".into());
    }
    let mut cmd = std::process::Command::new(bot);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    Ok(cmd)
}

/// A stand-in host without the game: it answers the joiner's hello and pings on the session's
/// port and code, so the network can be checked before anyone opens the game.
pub fn start_echo(resources: &Path, c: &CoopConfig) -> Res<std::process::Child> {
    check(&CoopConfig { role: "host".into(), ..c.clone() })?;
    bot(resources)?
        .args(["--serve-echo", "--port", &c.port.to_string(), "--token", &c.token])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(err("arrancar la prueba de conexión"))
}

#[derive(Serialize, Debug)]
pub struct PingResult {
    pub ok: bool,
    pub received: u32,
    pub sent: u32,
    pub avg_ms: Option<f64>,
    pub max_ms: Option<f64>,
    /// Who answered: "EchoHost" for the test, the host's name when its game is running.
    pub host_name: String,
    pub detail: String,
}

fn parse_ping(out: &str, code_ok: bool) -> PingResult {
    let num = |s: &str, key: &str| -> Option<f64> {
        let i = s.find(key)? + key.len();
        s[i..].split(|c: char| !(c.is_ascii_digit() || c == '.')).next()?.parse().ok()
    };
    let mut r = PingResult { ok: false, received: 0, sent: 0, avg_ms: None, max_ms: None, host_name: String::new(), detail: String::new() };
    if let Some(l) = out.lines().find(|l| l.contains("[OK] Connected to host '")) {
        r.host_name = l.split('\'').nth(1).unwrap_or("").to_string();
    }
    if let Some(l) = out.lines().find(|l| l.trim_start().starts_with("Summary:")) {
        if let Some((a, b)) = l.trim_start()["Summary:".len()..].trim().split(' ').next().and_then(|x| x.split_once('/')) {
            r.received = a.parse().unwrap_or(0);
            r.sent = b.parse().unwrap_or(0);
        }
        r.avg_ms = num(l, "avg=");
        r.max_ms = num(l, "max=");
    }
    r.ok = code_ok && r.received > 0;
    r.detail = if out.contains("[REJECTED]") {
        "Responde, pero con otro código: el anfitrión tiene que darte la invitación otra vez.".into()
    } else if out.contains("Failed to resolve") {
        "Esa dirección no existe en esta red.".into()
    } else if out.contains("[FAIL] No response") {
        "No contesta nadie. O el anfitrión no tiene la prueba (o el juego) en marcha, o su Windows bloquea la conexión, o la red no deja que los equipos se vean.".into()
    } else if r.ok && r.received < r.sent {
        format!("Hay conexión, pero se pierden {} de {} paquetes: la red va justa.", r.sent - r.received, r.sent)
    } else if r.ok {
        "Hay conexión: podéis jugar en esta red.".into()
    } else {
        "Contesta al saludo pero no a los pings: la red filtra el tráfico.".into()
    };
    r
}

/// Asks the host (the test above, or its game in co-op) for a hello and 5 pings.
pub fn ping(resources: &Path, c: &CoopConfig) -> Res<PingResult> {
    if !valid_addr(&c.host) {
        return Err("pega antes la invitación del anfitrión".into());
    }
    let out = bot(resources)?
        .args(["--ping", &c.host, "--token", &c.token, "--count", "5"])
        .output()
        .map_err(err("probar la conexión"))?;
    let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    Ok(parse_ping(&text, out.status.success()))
}

#[derive(Serialize, Default)]
pub struct CoopStatus {
    pub running: bool,
    pub updated_ms: u64,
    pub role: String,
    pub invite: String,
    pub upnp_external: String,
    pub peer_connected: bool,
    pub peer_name: String,
    pub rtt_ms: Option<f64>,
    pub natives_bound: bool,
    pub p2_ped_spawned: bool,
    pub toast: String,
}

/// What the mod publishes in logs\coop-status.json while the game runs.
pub fn status(paths: &Paths) -> Option<CoopStatus> {
    let text = fs::read_to_string(paths.logs().join("coop-status.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let b = |k: &str| v.get(k).and_then(|x| x.as_bool()).unwrap_or(false);
    Some(CoopStatus {
        running: b("running"),
        updated_ms: v.get("updated_epoch_ms").and_then(|x| x.as_u64()).unwrap_or(0),
        role: s("role"),
        invite: s("invite_string"),
        upnp_external: s("upnp_external"),
        peer_connected: b("peer_connected"),
        peer_name: s("peer_name"),
        rtt_ms: v.get("rtt_ms").and_then(|x| x.as_f64()),
        natives_bound: b("natives_bound"),
        p2_ped_spawned: b("p2_ped_spawned"),
        toast: s("toast"),
    })
}

/// The LAN address of this PC, for an invite before the game is up (the mod replaces it with the
/// public one when UPnP answers).
/// The address a friend on the same router reaches: the IPv4 of the adapter that has the router as
/// its gateway (Wi-Fi or Ethernet). A VPN that captures all traffic (OpenVPN, WireGuard) has no
/// gateway of its own, so it is skipped; virtual adapters (VMware, Hyper-V) have none either.
pub fn lan_ip() -> Option<String> {
    #[cfg(windows)]
    if let Some(ip) = gateway_adapter_ip() {
        return Some(ip);
    }
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?; // TEST-NET address: no packet is sent, it only picks the route
    Some(s.local_addr().ok()?.ip().to_string())
}

#[cfg(windows)]
fn gateway_adapter_ip() -> Option<String> {
    use windows_sys::Win32::NetworkManagement::IpHelper::*;
    use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
    let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size: u32 = 32 * 1024;
    let mut buf: Vec<u64> = Vec::new();
    for _ in 0..3 {
        buf = vec![0u64; (size as usize + 7) / 8];
        let r = unsafe { GetAdaptersAddresses(AF_INET as u32, flags, std::ptr::null(), buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH, &mut size) };
        if r == 0 {
            break;
        }
        if r != 111 {
            return None; // not ERROR_BUFFER_OVERFLOW
        }
    }
    let v4 = |sa: *const windows_sys::Win32::Networking::WinSock::SOCKADDR| -> Option<std::net::Ipv4Addr> {
        if sa.is_null() || unsafe { (*sa).sa_family } != AF_INET {
            return None;
        }
        let a = unsafe { (*(sa as *const SOCKADDR_IN)).sin_addr.S_un.S_addr };
        Some(std::net::Ipv4Addr::from(u32::from_be(a)))
    };
    let mut best: Option<(u8, std::net::Ipv4Addr)> = None;
    let mut ad = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
    while !ad.is_null() {
        let a = unsafe { &*ad };
        ad = a.Next;
        if a.OperStatus != 1 {
            continue; // not up
        }
        let mut gw = a.FirstGatewayAddress;
        let mut has_gw = false;
        while !gw.is_null() {
            let g = unsafe { &*gw };
            if v4(g.Address.lpSockaddr).map(|ip| !ip.is_unspecified()).unwrap_or(false) {
                has_gw = true;
            }
            gw = g.Next;
        }
        if !has_gw {
            continue;
        }
        let mut u = a.FirstUnicastAddress;
        while !u.is_null() {
            let un = unsafe { &*u };
            if let Some(ip) = v4(un.Address.lpSockaddr) {
                if !ip.is_link_local() && !ip.is_loopback() {
                    // Wired or Wi-Fi with a private address first.
                    let rank = if ip.is_private() { 0 } else { 1 };
                    if best.map(|(r, _)| rank < r).unwrap_or(true) {
                        best = Some((rank, ip));
                    }
                }
            }
            u = un.Next;
        }
    }
    best.map(|(_, ip)| ip.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lan_ip_is_the_router_side() {
        println!("lan ip: {:?}", lan_ip());
    }

    #[test]
    fn invites_and_ini() {
        let (a, t) = parse_invite(" 88.12.3.4:27960 | 1a2b3c4d5e6f7a8b ").unwrap();
        assert_eq!((a.as_str(), t.as_str()), ("88.12.3.4:27960", "1a2b3c4d5e6f7a8b"));
        assert!(parse_invite("88.12.3.4 | x").is_err());
        assert!(parse_invite("1.2.3.4:27960 | a b").is_err());
        assert!(parse_invite("1.2.3.4:27960 | ../../x").is_err());
        let mut c = CoopConfig::default();
        assert_eq!(c.token.len(), 16);
        assert_ne!(c.token, new_token());
        c.name = "Ana\nrole = host".into();
        assert!(check(&c).is_err());
        c.name = "Ana".into();
        c.role = "join".into();
        assert!(check(&c).is_err());
        c.host = "88.12.3.4:27960".into();
        check(&c).unwrap();
        let ini = ini_text(&c);
        assert!(ini.contains("role = join\r\nhost = 88.12.3.4:27960\r\n"));
        assert!(ini.contains("upnp = off"));
    }

    #[test]
    fn reads_ping_output() {
        let ok = "Pinging x\n[OK] Connected to host 'EchoHost' (host_game_hash=b9)\n  pong seq=1: rtt=5.54 ms\n\nSummary: 3/3 received | min=3.03 ms  avg=4.25 ms  max=5.54 ms\n";
        let r = parse_ping(ok, true);
        assert!(r.ok && r.received == 3 && r.sent == 3 && r.avg_ms == Some(4.25) && r.max_ms == Some(5.54) && r.host_name == "EchoHost");
        let r = parse_ping("Pinging x\n[REJECTED] Host 'EchoHost': rejected\n", false);
        assert!(!r.ok && r.detail.contains("otro código"));
        let r = parse_ping("  attempt 3/3 timed out...\n\n[FAIL] No response from 1.2.3.4:27960.\n", false);
        assert!(!r.ok && r.detail.starts_with("No contesta"));
    }
}

/// End to end without the game: a fake host serves its data-coop with the bundled coop-bot, a
/// fake joiner fetches it through fetch_host_save, then the mod is placed and a historia sync
/// takes it out again. Needs OCASO_TEST_DIR (an empty scratch folder) and OCASO_MAIN_SAVES (a
/// saves folder to copy, read only). Run with --ignored.
#[cfg(test)]
mod real_flow {
    use super::*;
    use std::path::PathBuf;

    fn fake_root(base: &Path, name: &str, saves: Option<&Path>) -> Paths {
        let r = base.join(name);
        fs::create_dir_all(r.join("bin")).unwrap();
        fs::write(r.join("bin").join("larp.exe"), b"").unwrap();
        let title = r.join("data").join(crate::util::TITLE_ID);
        fs::create_dir_all(&title).unwrap();
        fs::write(title.join("settings.ini"), "[look]\r\n").unwrap();
        if let Some(s) = saves {
            crate::util::copy_dir(s, &title.join("saves")).unwrap();
        }
        Paths::new(&r.to_string_lossy()).unwrap()
    }

    #[test]
    #[ignore]
    fn host_serves_joiner_fetches() {
        let base = PathBuf::from(std::env::var("OCASO_TEST_DIR").unwrap()).join(format!("coop-{}", new_token()));
        let main_saves = PathBuf::from(std::env::var("OCASO_MAIN_SAVES").unwrap());
        let res = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources").join("coop");
        let host = fake_root(&base, "host", Some(&main_saves));
        let join = fake_root(&base, "join", None);
        println!("{}", crate::saves::init_profile(&host, Profile::Coop, true).unwrap());
        println!("{}", crate::saves::init_profile(&join, Profile::Coop, false).unwrap());
        let host_slots = crate::saves::list_slots(&host, Profile::Coop);
        assert!(!host_slots.is_empty());

        let c = CoopConfig { role: "join".into(), name: "Amigo".into(), host: "127.0.0.1:27969".into(), port: 27969, token: new_token(), upnp: false };
        let mut server = std::process::Command::new(res.join("coop-bot.exe"))
            .args(["--serve-save", "--port", "27969", "--token", &c.token, "--data-dir"])
            .arg(host.data_dir(Profile::Coop))
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(800));
        let wrong = CoopConfig { token: "otro-codigo".into(), ..c.clone() };
        let refused = fetch_host_save(&join, &res, &wrong, 5);
        println!("wrong code -> {refused:?}");
        let got = fetch_host_save(&join, &res, &c, 5);
        let _ = server.kill();
        println!("fetch -> {got:?}");
        got.unwrap();
        assert!(refused.is_err());
        let join_slots = crate::saves::list_slots(&join, Profile::Coop);
        let names = |v: &Vec<crate::saves::Slot>| { let mut n: Vec<_> = v.iter().filter(|s| s.kind == "partida").map(|s| (s.id.clone(), s.version.clone())).collect(); n.sort(); n };
        println!("host {:?}\njoin {:?}", names(&host_slots), names(&join_slots));
        assert_eq!(names(&host_slots), names(&join_slots));

        let placed = place(&join, &res, &c).unwrap();
        crate::mods::record_placed(&join, &placed).unwrap();
        let ini = fs::read_to_string(join.root.join("mods").join(INI)).unwrap();
        assert!(ini.contains("role = join") && ini.contains("player_name = Amigo"));
        crate::mods::sync(&join, Profile::Main).unwrap();
        assert!(!join.root.join("mods").join(DLL).exists() && !join.root.join("mods").join(INI).exists());
        println!("ok: placed for co-op, taken out for historia");
    }
}
