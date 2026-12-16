//! Why a VODKA game ended, from what VODKA itself writes: its log (logs\play.log, which Ocaso
//! fills from vodka.exe's output), the crash log (data\7952987A\crashes.log) and its card memory
//! telemetry. Plus the PC's memory as VODKA asks for it (RAM, pagefile, video memory, free disk),
//! an ask-for-help report with private paths taken out, and moving the F10 settings between a
//! LarpCity and a VODKA when the keys are the same.
//!
//! The messages and limits come from VODKA 0.7.5 (sources cited next to each one); the wording is
//! Ocaso's own.

use crate::util::{err, Paths, Profile, Res};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------------------------
// The crash log
// ---------------------------------------------------------------------------------------------

/// One record of crashes.log: `unix time <t>, process <pid>` and what followed
/// (crates/larp-loader/src/crash.rs:61-70; written beside data\7952987A\temp, apps/larp/src/run.rs:272).
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct CrashRecord {
    pub unix: u64,
    pub pid: u32,
    pub text: String,
}

pub fn crashes_log(paths: &Paths, profile: Profile) -> PathBuf {
    paths.title_dir(profile).join("crashes.log")
}

fn read_tail(path: &Path, max: u64) -> Option<String> {
    let mut f = fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(max))).ok()?;
    let mut b = vec![];
    f.read_to_end(&mut b).ok()?;
    Some(String::from_utf8_lossy(&b).into_owned())
}

/// The records of a crash log, oldest first. Only a header at the start of a line opens a record:
/// the title's own output, quoted in a record, may contain the same words.
pub fn parse_crashes(text: &str) -> Vec<CrashRecord> {
    let mut out: Vec<CrashRecord> = vec![];
    for line in text.split('\n') {
        let header = line.trim_end_matches('\r').strip_prefix("unix time ").and_then(|rest| {
            let (t, p) = rest.split_once(", process ")?;
            Some((t.trim().parse::<u64>().ok()?, p.trim().parse::<u32>().ok()?))
        });
        match (header, out.last_mut()) {
            (Some((unix, pid)), _) => out.push(CrashRecord { unix, pid, text: String::new() }),
            (None, Some(r)) => {
                r.text.push_str(line.trim_end_matches('\r'));
                r.text.push('\n');
            }
            (None, None) => {}
        }
    }
    for r in &mut out {
        r.text = r.text.trim().to_string();
    }
    out
}

// ---------------------------------------------------------------------------------------------
// What the log says
// ---------------------------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Finding {
    pub id: String,
    /// "fail", "warn" or "info".
    pub severity: String,
    /// What happened, in one sentence.
    pub cause: String,
    /// What to do, in order.
    pub fixes: Vec<String>,
    /// The lines that show it (private paths taken out).
    pub evidence: Vec<String>,
    /// An Ocaso page that helps: graficos, rendimiento, ports, diagnostico...
    pub page: Option<String>,
}

fn finding(id: &str, severity: &str, cause: String, fixes: &[&str], page: Option<&str>) -> Finding {
    Finding { id: id.into(), severity: severity.into(), cause, fixes: fixes.iter().map(|s| s.to_string()).collect(), evidence: vec![], page: page.map(String::from) }
}

// What to do, shared by several causes.
const VERIFY: &str = "Comprueba que la copia del juego está completa: vuelve a copiar la carpeta del juego si dudas.";
const UPDATE: &str = "Mira en «ports» si hay una versión nueva de VODKA.";
const REPORT: &str = "Si vuelve a pasar, prepara el informe y pásaselo a quien te ayude.";
const PAGEFILE: &str = "Deja el archivo de paginación de Windows en «administrado por el sistema», con 20 GB libres en su disco.";
const HEAVY: &str = "Cierra los programas que gastan memoria (navegador, otros juegos) antes de jugar.";
const DRIVER: &str = "Actualiza el controlador de la gráfica y reinicia el PC.";
const SERIES_S: &str = "Prueba una partida con la consola Series S, que pide menos a la gráfica.";
const FRAMEGEN: &str = "Prueba con la generación de fotogramas apagada.";
const AGAIN: &str = "Vuelve a jugar: los shaders ya compilados se guardan y no se repiten.";

/// The last fault header of a text: `larp: unhandled exception 0x<code> at <module>+0x<offset>`
/// (crates/larp-loader/src/crash.rs:632-635). Returns (code, module, offset) in lower case.
pub fn fault_site(text: &str) -> Option<(u32, String, Option<u64>)> {
    text.lines().rev().find_map(|line| {
        let t = line.trim();
        let t = t.strip_prefix("larp: ").unwrap_or(t);
        let rest = t.strip_prefix("unhandled exception 0x")?;
        let (code, at) = rest.split_once(" at ")?;
        let code = u32::from_str_radix(code.trim(), 16).ok()?;
        let token = at.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
        if token.len() > 120 {
            return None;
        }
        match token.rsplit_once("+0x") {
            Some((m, off)) if !m.is_empty() && off.bytes().all(|b| b.is_ascii_hexdigit()) => Some((code, m.to_string(), u64::from_str_radix(off, 16).ok())),
            _ => Some((code, token, None)),
        }
    })
}

fn is_image(module: &str) -> bool {
    module.starts_with("larp-image-") && module.ends_with(".dll")
}

fn lines_matching(text: &str, needles: &[&str], max: usize) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for l in text.lines() {
        let low = l.to_ascii_lowercase();
        if needles.iter().any(|n| low.contains(n)) {
            let s = redact(&shorten(l));
            if !out.contains(&s) {
                out.push(s);
            }
        }
    }
    let n = out.len();
    out.into_iter().skip(n.saturating_sub(max)).collect()
}

fn shorten(l: &str) -> String {
    let l = l.trim();
    // A tracing time stamp first ("2026-12-15T10:00:00.000Z"): it goes.
    let l = match l.split_once(' ') {
        Some((first, rest)) if first.len() >= 19 && first.as_bytes().get(4) == Some(&b'-') => rest.trim(),
        _ => l,
    };
    if l.chars().count() > 240 { l.chars().take(240).collect::<String>() + "…" } else { l.to_string() }
}

/// Reads why the game ended, the main cause first. `text` is the log and the newest crash record;
/// `code` the exit code Windows gave, when Ocaso saw it.
pub fn classify(text: &str, code: Option<u32>) -> Vec<Finding> {
    let low = text.to_ascii_lowercase();
    let site = fault_site(text);
    let code = site.as_ref().map(|s| s.0).or(code);
    let module = site.as_ref().map(|s| s.1.clone()).unwrap_or_default();
    let image_off = site.as_ref().and_then(|s| if is_image(&s.1) { s.2 } else { None });
    let mut v: Vec<Finding> = vec![];
    let add = |v: &mut Vec<Finding>, mut f: Finding, needles: &[&str]| {
        f.evidence = lines_matching(text, needles, 3);
        v.push(f);
    };

    // Startup errors VODKA prints as "Error: ..." (crates/larp-gpu/src/host.rs:1942-1948,
    // apps/larp/src/pieces.rs:493, launcher process/crash.rs:30-37).
    if let Some(i) = low.find("larp: unimplemented import ") {
        let rest = &text[i + "larp: unimplemented import ".len()..];
        let what: String = rest.split_whitespace().next().unwrap_or("").chars().take(120).collect();
        // launcher/src-tauri/src/process/crash.rs:79
        if what.eq_ignore_ascii_case("libHttpClient.GDK.dll!HCInitialize") {
            add(&mut v, finding("import_http", "fail", "El juego no pudo poner en marcha su cliente de red (libHttpClient.GDK.dll!HCInitialize).".into(), &[VERIFY, UPDATE], Some("ports")), &["unimplemented import"]);
        } else {
            add(&mut v, finding("import", "fail", format!("El juego pidió una función que VODKA aún no tiene: {what}."), &[UPDATE, VERIFY, REPORT], Some("ports")), &["unimplemented import"]);
        }
    }
    if low.contains("d3d12 sdk version configuration of the host exe is invalid") || low.contains("(c++ .j = 0x887e0003 thrown)") {
        add(&mut v, finding("agility", "fail", "Direct3D 12 rechazó la configuración del Agility SDK que acompaña a vodka.exe (0x887E0003).".into(), &["En «ports», pulsa «configurar» en VODKA: Ocaso vuelve a poner sus componentes comprobados.", DRIVER], Some("ports")), &["sdk version configuration", "0x887e0003"]);
    }
    if low.contains("vodka requires direct3d 12 enhanced barriers") {
        add(&mut v, finding("barriers", "fail", "Tu gráfica o su controlador no ofrece las «enhanced barriers» de Direct3D 12 que VODKA necesita (0x887A0004).".into(), &[DRIVER, "VODKA está probado con NVIDIA RTX; las Radeon RDNA 2 o más nuevas son experimentales."], None), &["enhanced barriers"]);
    } else if let Some(i) = low.find("vodka could not initialize direct3d 12 (") {
        let c: String = text[i + "vodka could not initialize direct3d 12 (".len()..].chars().take_while(|c| *c != ')').take(12).collect();
        add(&mut v, finding("d3d12", "fail", format!("VODKA no pudo poner en marcha Direct3D 12 ({c})."), &[DRIVER, "En «ports», pulsa «configurar» en VODKA para revisar sus componentes."], Some("ports")), &["could not initialize direct3d 12"]);
    }
    if low.contains("no table of the pieces' functions for this build") {
        add(&mut v, finding("game_build", "fail", "VODKA no reconoce esta versión del juego.".into(), &[VERIFY, UPDATE], Some("ports")), &["no table of the pieces"]);
    }
    if low.contains("error: malformed image:") {
        add(&mut v, finding("image_malformed", "fail", "VODKA no pudo leer el ejecutable del juego (game_scarlett_master.exe).".into(), &[VERIFY], None), &["malformed image"]);
    }
    if low.contains("error: loadlibraryexw(") && low.contains("larp-image-") && low.contains(".dll) failed:") {
        add(&mut v, finding("image_load", "fail", "Windows no pudo cargar la copia del juego que VODKA guarda en su caché (larp-image).".into(), &["Mira si el antivirus la ha bloqueado o puesto en cuarentena.", VERIFY, UPDATE], None), &["loadlibraryexw("]);
    }
    // Memory (launcher process/diagnose.rs:125-130 and :204; crates/larp-hle/src/modules/xmem.rs:1504).
    if low.contains("windows commit limit reached") || low.contains("os error 1455") || low.contains("paging file is too small") {
        add(&mut v, finding("commit", "fail", "Windows se quedó sin memoria virtual: el archivo de paginación no dio para más (error 1455).".into(), &[PAGEFILE, HEAVY, "Reinicia Windows antes de volver a jugar."], Some("rendimiento")), &["commit limit", "os error 1455", "paging file"]);
    }
    if low.contains("llvm error: out of memory") {
        add(&mut v, finding("llvm_memory", "fail", "El compilador de shaders se quedó sin memoria.".into(), &[HEAVY, PAGEFILE], Some("rendimiento")), &["llvm error"]);
    }
    // The card (crates/larp-gpu/src/host.rs:1814-1830, crates/larp-hle/src/modules/d3d12x.rs:26-31).
    let gpu_codes = ["0x887a0005", "0x887a0006", "0x887a0007"];
    if low.contains("larp: host gpu failure") || low.contains("device removed") || gpu_codes.iter().any(|c| low.contains(c)) || matches!(code, Some(0x887A_0005..=0x887A_0007)) {
        let reason = if low.contains("887a0006") {
            "la gráfica se colgó, DXGI_ERROR_DEVICE_HUNG"
        } else if low.contains("887a0007") {
            "el controlador se reinició, DXGI_ERROR_DEVICE_RESET"
        } else {
            "la gráfica se perdió, DXGI_ERROR_DEVICE_REMOVED"
        };
        add(&mut v, finding("gpu_lost", "fail", format!("La tarjeta gráfica dejó de responder ({reason})."), &[DRIVER, SERIES_S, "Baja los gráficos y cierra superposiciones (grabación, chat de voz)."], Some("graficos")), &["host gpu failure", "device removed", "887a000"]);
    }
    // The fault itself (launcher process/diagnose.rs:238-310, process/crash.rs:79-101).
    let watchdog = matches!(image_off, Some(0x2215c35 | 0x23cf683)) && matches!(code, Some(0xC000_0005 | 0x8000_0003));
    let fault = ["unhandled exception"];
    match code {
        _ if watchdog => add(&mut v, finding("watchdog", "warn", "Un fotograma o la compilación de un shader tardó más de 30 segundos y VODKA cortó la partida.".into(), &[AGAIN, "Prepara los shaders antes de jugar (página Diagnóstico).", HEAVY], Some("diagnostico")), &fault),
        Some(0x8000_0003) => {
            let (id, cause, fixes): (&str, String, Vec<&str>) = match image_off {
                Some(0x3e42541) => ("ttdb_missing", "Falta data\\ttdb\\graphics\\ttdb_graphics.ttpf en la carpeta del juego.".into(), vec![VERIFY]),
                Some(0x2237178 | 0x2237320) => ("appdata_rpf", "Falta appdata0.rpf o está dañado: game_scarlett_master.exe tiene que estar en la misma carpeta que los .rpf.".into(), vec![VERIFY]),
                Some(0x2219650) => ("series_s_dlaa", "El juego paró en una comprobación conocida (+0x2219650): pasa con Nativo/DLAA en Series S.".into(), vec!["Con Series S, usa el escalado en Calidad o Rendimiento.", REPORT]),
                Some(0x1ce6e13 | 0x29defb1) => ("rpf_corrupt", "Un archivo .rpf del juego está dañado o incompleto.".into(), vec![VERIFY]),
                _ => ("breakpoint", format!("El juego se detuvo en una comprobación interna (0x80000003) en {}.", site_text(&site)), vec![VERIFY, REPORT]),
            };
            add(&mut v, finding(id, "fail", cause, &fixes, None), &fault);
        }
        Some(0xC000_0005) => {
            if module == "amdxc64.dll" {
                add(&mut v, finding("amd_compiler", "fail", "El fallo fue en el compilador de shaders de AMD (amdxc64.dll).".into(), &["Actualiza el controlador de Radeon.", SERIES_S], None), &fault);
            } else if matches!(module.as_str(), "nvwgf2umx.dll" | "sl.interposer.dll") || module.contains("mfgunlocker") {
                add(&mut v, finding("frame_gen", "fail", format!("El fallo fue en el controlador de NVIDIA o en la generación de fotogramas ({module})."), &[FRAMEGEN, DRIVER], Some("graficos")), &fault);
            } else if image_off.is_some() {
                add(&mut v, finding("access_game", "fail", "El juego leyó memoria que no debía (0xC0000005) dentro de su propio código.".into(), &[PAGEFILE, VERIFY], None), &fault);
            } else {
                add(&mut v, finding("access", "fail", format!("Acceso a memoria no válido (0xC0000005) en {}.", site_text(&site)), &[PAGEFILE, FRAMEGEN, REPORT], None), &fault);
            }
        }
        Some(0xC000_001D) => add(&mut v, finding("illegal_instruction", "fail", format!("El procesador encontró una instrucción que no tiene (0xC000001D) en {}.", site_text(&site)), &["Pon el modelo de tu procesador en el informe: las compilaciones de VODKA marcadas x86-64-v3 piden AVX2.", REPORT], None), &fault),
        Some(0xE06D_7363) => {
            // launcher process/diagnose.rs:316-383
            let hint = if gpu_codes.iter().any(|c| low.contains(&c[2..])) {
                "El controlador de la gráfica se reinició."
            } else if low.contains("8007000e") || low.contains("bad_alloc") || low.contains("out of memory") {
                "Windows se quedó sin memoria."
            } else if low.contains("sl.") || low.contains("mfgunlocker") || low.contains("nvngx") {
                "Vino de DLSS o de la generación de fotogramas."
            } else {
                "El registro no dice de dónde vino."
            };
            add(&mut v, finding("cpp", "fail", format!("El juego o un componente gráfico lanzó un error que nadie atendió (0xE06D7363). {hint}"), &[DRIVER, FRAMEGEN, REPORT], None), &["0xe06d7363", "title said:"]);
        }
        _ => {}
    }
    // An internal VODKA error (a Rust panic): crates/larp-loader/src/crash.rs:41-48.
    if low.contains("panicked at") || low.contains("larp: panic on thread") {
        let at = text.lines().find(|l| l.contains("panicked at") || l.contains("larp: panic on thread")).map(|l| redact(&shorten(l))).unwrap_or_default();
        let at: String = at.chars().take(160).collect();
        add(&mut v, finding("panic", "fail", format!("VODKA se paró por un error interno suyo: {at}"), &[UPDATE, REPORT], Some("ports")), &["panicked at", "panic on thread"]);
    }
    // Repeated archive read failures (launcher process/evidence.rs:256-270).
    let archive = low.lines().filter(|l| l.contains("dstorage: request failed:") && l.contains("zlib")).count();
    if archive >= 2 {
        add(&mut v, finding("archive", "fail", format!("El juego falló {archive} veces al leer sus archivos comprimidos."), &[VERIFY, "Comprueba el disco donde está el juego (propiedades del disco, «comprobar»)."], None), &["dstorage: request failed"]);
    }
    if code == Some(78) && v.is_empty() {
        add(&mut v, finding("dxr", "fail", "Tu gráfica no tiene trazado de rayos por hardware (DirectX Raytracing), que el juego necesita (código 78).".into(), &["Hace falta una NVIDIA RTX 20 o más nueva, o una Radeon RX 6000 o más nueva."], None), &[]);
    }
    if v.is_empty() {
        match code {
            Some(0xC000_0409) => add(&mut v, finding("c409", "warn", "El juego se cerró con 0xC0000409: ese código solo no dice la causa.".into(), &[REPORT], None), &["error", "panic"]),
            Some(c) if c != 0 => add(&mut v, finding("unknown", "warn", format!("El juego se cerró solo con el código 0x{c:08X}, y el registro no dice por qué."), &[UPDATE, REPORT], None), &[]),
            _ => {}
        }
    }
    v
}

fn site_text(site: &Option<(u32, String, Option<u64>)>) -> String {
    match site {
        Some((_, m, Some(o))) => format!("{m}+0x{o:x}"),
        Some((_, m, None)) if !m.is_empty() => m.clone(),
        _ => "un punto que el registro no dice".into(),
    }
}

// ---------------------------------------------------------------------------------------------
// Card memory telemetry
// ---------------------------------------------------------------------------------------------

/// The "card memory summary" line VODKA logs every few seconds of play
/// (crates/larp-gpu/src/cardmem.rs:560-590): process memory and what Windows had left.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct MemTelemetry {
    pub samples: u64,
    pub last_ram_mb: Option<u64>,
    pub last_committed_mb: Option<u64>,
    pub last_pc_ram_free_mb: Option<u64>,
    pub last_pc_commit_free_mb: Option<u64>,
    pub max_ram_mb: Option<u64>,
    pub max_committed_mb: Option<u64>,
    pub min_pc_ram_free_mb: Option<u64>,
    pub min_pc_commit_free_mb: Option<u64>,
    pub card_mb: Option<u64>,
    pub budget_mb: Option<u64>,
}

fn field(line: &str, key: &str) -> Option<u64> {
    let needle = format!(" {key}=");
    let i = line.find(&needle)? + needle.len();
    let v: String = line[i..].chars().take_while(|c| c.is_ascii_digit()).collect();
    v.parse().ok()
}

pub fn mem_telemetry(log: &str) -> Option<MemTelemetry> {
    let mut t = MemTelemetry::default();
    let max = |a: Option<u64>, b: Option<u64>| match (a, b) {
        (Some(x), Some(y)) => Some(x.max(y)),
        (x, y) => x.or(y),
    };
    let min = |a: Option<u64>, b: Option<u64>| match (a, b) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (x, y) => x.or(y),
    };
    for l in log.lines().filter(|l| l.contains("card memory summary")) {
        t.samples += 1;
        let (ram, com, rfree, cfree) = (field(l, "ram_mb"), field(l, "committed_mb"), field(l, "pc_ram_free_mb"), field(l, "pc_commit_free_mb"));
        t.last_ram_mb = ram;
        t.last_committed_mb = com;
        t.last_pc_ram_free_mb = rfree;
        t.last_pc_commit_free_mb = cfree;
        t.max_ram_mb = max(t.max_ram_mb, ram);
        t.max_committed_mb = max(t.max_committed_mb, com);
        t.min_pc_ram_free_mb = min(t.min_pc_ram_free_mb, rfree);
        t.min_pc_commit_free_mb = min(t.min_pc_commit_free_mb, cfree);
        t.card_mb = field(l, "card_mb").or(t.card_mb);
        t.budget_mb = field(l, "budget_mb").or(t.budget_mb);
    }
    (t.samples > 0).then_some(t)
}

/// What the telemetry says about memory. The limits are Ocaso's: 1 GB of commit or RAM left is
/// where Windows starts refusing memory and paging hard.
pub fn telemetry_findings(t: &MemTelemetry) -> Vec<Finding> {
    let mut v = vec![];
    if let Some(m) = t.min_pc_commit_free_mb.filter(|m| *m < 1024) {
        v.push(finding("tele_commit", "warn", format!("Durante la partida a Windows le quedaron solo {m} MB de memoria comprometida libre."), &[PAGEFILE, HEAVY], Some("rendimiento")));
    }
    if let Some(m) = t.min_pc_ram_free_mb.filter(|m| *m < 1024) {
        v.push(finding("tele_ram", "warn", format!("Durante la partida al PC le quedaron solo {m} MB de RAM libre."), &[HEAVY], Some("rendimiento")));
    }
    v
}

// ---------------------------------------------------------------------------------------------
// The PC's memory as VODKA asks for it
// ---------------------------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug, PartialEq)]
pub enum Pagefile {
    /// Turned off.
    Off,
    /// Windows manages its size (on these drives).
    Managed(Vec<String>),
    /// Fixed sizes: the combined maximum in MB.
    Fixed(u64),
    Unknown,
}

/// The `PagingFiles` value of Memory Management, as `reg query` prints a REG_MULTI_SZ (entries
/// joined by a literal `\0`). An entry with sizes `path initial max` is fixed unless both are 0;
/// `?:\pagefile.sys` or a path alone is system managed.
pub fn parse_pagefile(value: &str) -> Pagefile {
    let mut fixed: BTreeMap<String, u64> = BTreeMap::new();
    let mut managed: Vec<String> = vec![];
    let mut any = false;
    for entry in value.split("\\0").map(str::trim).filter(|e| !e.is_empty()) {
        any = true;
        let entry = entry.trim_start_matches("\\??\\");
        let words: Vec<&str> = entry.split_whitespace().collect();
        let nums: Vec<u64> = words.iter().rev().take(2).filter_map(|w| w.parse().ok()).collect();
        let drive = if entry.as_bytes().get(1) == Some(&b':') && entry.as_bytes()[0].is_ascii_alphabetic() { format!("{}:", entry[..1].to_ascii_uppercase()) } else { "?".into() };
        if nums.len() == 2 && (nums[0] != 0 || nums[1] != 0) {
            let path = words[..words.len() - 2].join(" ").to_ascii_lowercase();
            let e = fixed.entry(path).or_insert(0);
            *e = (*e).max(nums[0]); // nums[0] is the last word: the maximum
        } else if !managed.contains(&drive) {
            managed.push(drive);
        }
    }
    if !managed.is_empty() {
        Pagefile::Managed(managed)
    } else if any {
        Pagefile::Fixed(fixed.values().sum())
    } else {
        Pagefile::Off
    }
}

fn pagefile_now() -> Pagefile {
    let out = crate::util::hidden_command("reg")
        .args(["query", r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management", "/v", "PagingFiles"])
        .output();
    let Ok(out) = out else { return Pagefile::Unknown };
    let text = String::from_utf8_lossy(&out.stdout);
    match text.lines().find(|l| l.contains("PagingFiles")) {
        Some(l) => parse_pagefile(l.split_once("REG_MULTI_SZ").map(|(_, v)| v).unwrap_or("")),
        None if out.status.success() => Pagefile::Off,
        None => Pagefile::Unknown,
    }
}

/// Free MB on the drive that holds `p`.
pub fn free_mb(p: &Path) -> Option<u64> {
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let target = p.to_string_lossy().to_ascii_lowercase();
    disks
        .list()
        .iter()
        .filter(|d| target.starts_with(&d.mount_point().to_string_lossy().to_ascii_lowercase()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| d.available_space() / 1_048_576)
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct MemoryFacts {
    pub ram_mb: u64,
    pub ram_free_mb: u64,
    pub commit_limit_mb: u64,
    pub commit_used_mb: u64,
    pub pagefile: String,
    pub pagefile_mb: Option<u64>,
    pub gpus: Vec<(String, u32, u32)>,
    pub cache_free_mb: Option<u64>,
    pub system_free_mb: Option<u64>,
}

/// The checks VODKA's own launcher makes, worded by Ocaso: 16 GB of RAM (pcsetup checks.rs:472-481),
/// a commit limit of 36 GB with any fixed pagefile at least 16 GB (pagefile.rs:106-151), 20 GB free
/// for a system-managed pagefile and on the cache drive (pagefile.rs:121-131, checks.rs:484-495), and
/// 8 GB cards on Series S (process/diagnose.rs:359-361).
pub fn memory_findings(m: &MemoryFacts, pf: &Pagefile) -> Vec<Finding> {
    let mut v = vec![];
    if m.ram_mb > 0 && m.ram_mb < 15 * 1024 {
        v.push(finding("ram", "warn", format!("Tienes {} GB de RAM: VODKA pide 16 GB o más.", (m.ram_mb as f64 / 1024.0).round()), &[PAGEFILE, HEAVY], Some("rendimiento")));
    }
    let wanted = (36 * 1024u64).saturating_sub(m.ram_mb).max(16 * 1024);
    match pf {
        Pagefile::Off => v.push(finding("pagefile_off", "fail", "El archivo de paginación de Windows está apagado: el juego cerrará con el error 1455.".into(), &[PAGEFILE], None)),
        Pagefile::Fixed(mb) if *mb < wanted => v.push(finding("pagefile_small", "fail", format!("El archivo de paginación tiene un tamaño fijo de {} GB: el juego y el compilador de shaders pueden quedarse sin memoria.", mb / 1024), &[PAGEFILE], None)),
        Pagefile::Managed(_) if m.system_free_mb.is_some_and(|f| f < 20 * 1024) => v.push(finding("pagefile_disk", "warn", format!("Windows administra el archivo de paginación, pero su disco solo tiene {} GB libres: necesita unos 20 GB para crecer.", m.system_free_mb.unwrap_or(0) / 1024), &["Libera espacio en el disco de Windows."], None)),
        _ => {}
    }
    if m.commit_limit_mb > 0 && m.commit_limit_mb.saturating_sub(m.commit_used_mb) < 8192 {
        v.push(finding("commit_now", "warn", format!("Ahora mismo Windows solo tiene {} MB de memoria comprometida libre.", m.commit_limit_mb.saturating_sub(m.commit_used_mb)), &[HEAVY], Some("rendimiento")));
    }
    if let Some(f) = m.cache_free_mb.filter(|f| *f < 20 * 1024) {
        v.push(finding("cache_disk", "warn", format!("El disco de la caché de shaders solo tiene {} GB libres: deja al menos 20 GB.", f / 1024), &["Libera espacio en ese disco."], None));
    }
    for (name, vram, _) in &m.gpus {
        if *vram > 0 && *vram <= 8 * 1024 {
            v.push(finding("vram_8", "info", format!("{name} tiene {} GB de memoria de vídeo: con 8 GB, VODKA recomienda la consola Series S.", (*vram as f64 / 1024.0).round()), &[SERIES_S], Some("graficos")));
        }
    }
    v
}

pub fn memory_facts(paths: &Paths, pf: &Pagefile) -> MemoryFacts {
    let hw = crate::system::hardware();
    let sys = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    MemoryFacts {
        ram_mb: hw.ram_mb,
        ram_free_mb: hw.ram_free_mb,
        commit_limit_mb: hw.commit_limit_mb,
        commit_used_mb: hw.commit_used_mb,
        pagefile: match pf {
            Pagefile::Off => "apagado".into(),
            Pagefile::Managed(d) => format!("administrado por el sistema ({})", d.join(", ")),
            Pagefile::Fixed(mb) => format!("fijo, hasta {} GB", mb / 1024),
            Pagefile::Unknown => "no se pudo leer".into(),
        },
        pagefile_mb: (hw.commit_limit_mb > hw.ram_mb).then(|| hw.commit_limit_mb - hw.ram_mb),
        gpus: hw.gpus.iter().map(|g| (g.name.clone(), g.vram_mb, g.vram_used_mb)).collect(),
        cache_free_mb: free_mb(&paths.cache()),
        system_free_mb: free_mb(Path::new(&format!("{sys}\\"))),
    }
}

// ---------------------------------------------------------------------------------------------
// Private data out of what is shared
// ---------------------------------------------------------------------------------------------

/// Takes the user's folder, name and the PC's name out of a text: `C:\Users\<name>` becomes
/// `%USERPROFILE%` (any drive, either slash, any case), and the account and computer names `<usuario>`
/// and `<equipo>`.
pub fn redact(text: &str) -> String {
    redact_with(text, &std::env::var("USERNAME").unwrap_or_default(), &std::env::var("COMPUTERNAME").unwrap_or_default())
}

pub fn redact_with(text: &str, user: &str, host: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        // <letter>:\Users\<name> or <letter>:/Users/<name>
        if i + 9 <= bytes.len() && bytes[i].is_ascii_alphabetic() && bytes[i + 1] == b':' && matches!(bytes[i + 2], b'\\' | b'/') && bytes[i + 3..i + 8].eq_ignore_ascii_case(b"users") && matches!(bytes[i + 8], b'\\' | b'/') {
            let mut j = i + 9;
            while j < bytes.len() && !matches!(bytes[j], b'\\' | b'/' | b'"' | b'\'' | b'\r' | b'\n' | b';' | b',' | b')' | b']') {
                j += 1;
            }
            if j > i + 9 {
                out.push_str("%USERPROFILE%");
                i = j;
                continue;
            }
        }
        let c = text[i..].chars().next().unwrap();
        out.push(c);
        i += c.len_utf8();
    }
    let mut s = out;
    // The longer name first: "PC-PEPE" before "Pepe".
    let mut names = [(user, "<usuario>"), (host, "<equipo>")];
    names.sort_by_key(|(n, _)| std::cmp::Reverse(n.chars().count()));
    for (name, label) in names {
        if name.chars().count() >= 3 {
            s = replace_ci(&s, name, label);
        }
    }
    s
}

fn replace_ci(s: &str, needle: &str, with: &str) -> String {
    let low = s.to_lowercase();
    let n = needle.to_lowercase();
    if low.len() != s.len() || !low.contains(&n) {
        return s.to_string();
    }
    let mut out = String::new();
    let mut last = 0;
    for (i, _) in low.match_indices(&n) {
        out.push_str(&s[last..i]);
        out.push_str(with);
        last = i + n.len();
    }
    out.push_str(&s[last..]);
    out
}

/// The report to ask for help with VODKA (vodka.exe has no zip-logs of its own): the last game's
/// log, the shader preparation log, the end of the crash log, the F10 settings and Ocaso's
/// checks, every file with private paths and names taken out. Never the saves.
pub fn zip_report(paths: &Paths) -> Res<String> {
    let dir = paths.logs();
    fs::create_dir_all(&dir).map_err(err("crear logs"))?;
    let out = dir.join(format!("ocaso-informe-vodka-{}.zip", crate::util::stamp()));
    let f = fs::File::create(&out).map_err(err("crear el informe"))?;
    let mut z = zip::ZipWriter::new(f);
    let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut put = |name: &str, text: &str| -> Res<()> {
        z.start_file(name, opt).map_err(err("escribir el informe"))?;
        z.write_all(redact(text).as_bytes()).map_err(err("escribir el informe"))
    };
    const MAX: u64 = 4 << 20;
    for (name, p) in [
        ("play.log", dir.join("play.log")),
        ("play.log.err", dir.join("play.log.err")),
        ("prepare-shaders.log", dir.join("prepare-shaders.log")),
        ("crashes.log", crashes_log(paths, Profile::Main)),
        ("settings.ini", paths.settings_ini(Profile::Main)),
    ] {
        if let Some(t) = read_tail(&p, MAX) {
            put(name, &t)?;
        }
    }
    let mut summary = String::new();
    for c in crate::system::diagnose(paths, false) {
        summary.push_str(&format!("[{}] {}: {}\r\n", c.status, c.title, c.detail));
    }
    let pf = pagefile_now();
    let m = memory_facts(paths, &pf);
    summary.push_str(&format!(
        "\r\nRAM {} MB ({} libres), memoria comprometida {}/{} MB, paginación: {}\r\n",
        m.ram_mb, m.ram_free_mb, m.commit_used_mb, m.commit_limit_mb, m.pagefile
    ));
    for (g, vram, used) in &m.gpus {
        summary.push_str(&format!("{g}: {vram} MB de vídeo ({used} en uso)\r\n"));
    }
    put("ocaso-comprobacion.txt", &summary)?;
    z.finish().map_err(err("cerrar el informe"))?;
    Ok(out.to_string_lossy().into_owned())
}

// ---------------------------------------------------------------------------------------------
// The whole picture, for Diagnóstico and the card after a crash
// ---------------------------------------------------------------------------------------------

#[derive(Serialize, Default)]
pub struct VodkaDiagnosis {
    pub vodka: bool,
    pub log_found: bool,
    pub log_modified: Option<String>,
    /// The newest crash record, when it is newer than the last game's log started.
    pub crash: Option<CrashRecord>,
    pub crash_count: usize,
    pub findings: Vec<Finding>,
    pub telemetry: Option<MemTelemetry>,
    pub memory: MemoryFacts,
    pub memory_findings: Vec<Finding>,
}

pub fn diagnosis(paths: &Paths, code: Option<u32>) -> VodkaDiagnosis {
    let mut d = VodkaDiagnosis { vodka: paths.vodka, ..Default::default() };
    let log = crate::perf::read_log_text(paths);
    d.log_found = log.is_some();
    let (text, modified) = log.unwrap_or_default();
    d.log_modified = modified;
    let records = read_tail(&crashes_log(paths, Profile::Main), 256 * 1024).map(|t| parse_crashes(&t)).unwrap_or_default();
    d.crash_count = records.len();
    // Only a crash of the last game: not older than its log.
    let log_time = fs::metadata(paths.logs().join("play.log")).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs());
    d.crash = records.last().filter(|r| log_time.is_none_or(|t| r.unix + 600 >= t)).cloned().map(|mut r| {
        r.text = redact(&r.text);
        r
    });
    let mut all = String::new();
    if let Some(r) = &d.crash {
        all.push_str(&r.text);
        all.push('\n');
    }
    // The end of the log is where an ending is told.
    let tail: Vec<&str> = text.lines().rev().take(400).collect();
    for l in tail.into_iter().rev() {
        all.push_str(l);
        all.push('\n');
    }
    d.findings = classify(&all, code);
    d.telemetry = mem_telemetry(&text);
    if let Some(t) = &d.telemetry {
        d.findings.extend(telemetry_findings(t));
    }
    let pf = pagefile_now();
    d.memory = memory_facts(paths, &pf);
    d.memory_findings = memory_findings(&d.memory, &pf);
    d
}

#[tauri::command]
pub async fn vodka_diagnosis(state: tauri::State<'_, crate::AppState>, code: Option<u32>) -> Res<VodkaDiagnosis> {
    let p = crate::paths(&state)?;
    crate::blocking(move || Ok(diagnosis(&p, code))).await
}

// ---------------------------------------------------------------------------------------------
// Moving the F10 settings between a LarpCity and a VODKA
// ---------------------------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Move {
    pub key: String,
    pub from: String,
    pub to: String,
    /// "copiar": same key, a value the target accepts and different; "igual": already the same;
    /// "no_existe": the target has no such key; "no_valido": the target does not accept that value.
    pub status: String,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Migration {
    pub from_name: String,
    pub to_name: String,
    pub moves: Vec<Move>,
    /// Keys only the target has: they keep their values.
    pub only_target: Vec<String>,
}

fn accepts(o: &crate::ini::IniOption, v: &str) -> bool {
    if v.eq_ignore_ascii_case("default") {
        return true;
    }
    if o.values.iter().any(|x| x.eq_ignore_ascii_case(v)) {
        return true;
    }
    if o.range.is_none() && !o.values.is_empty() {
        return false;
    }
    match (o.range, v.parse::<f64>()) {
        (Some((a, b)), Ok(x)) => x >= a && x <= b,
        (Some(_), Err(_)) => false,
        (None, _) => true,
    }
}

/// Compares two settings.ini texts key by key (the documented `; Values:` of the target decide).
pub fn compare(from: &str, to: &str) -> (Vec<Move>, Vec<String>) {
    let src = crate::ini::parse_settings(from);
    let dst = crate::ini::parse_settings(to);
    let mut moves = vec![];
    for s in &src {
        let status = match dst.iter().rev().find(|d| d.key == s.key) {
            None => "no_existe",
            Some(d) if d.value.eq_ignore_ascii_case(&s.value) => "igual",
            Some(d) if !accepts(d, &s.value) => "no_valido",
            Some(_) => "copiar",
        };
        let to_v = dst.iter().rev().find(|d| d.key == s.key).map(|d| d.value.clone()).unwrap_or_default();
        if !moves.iter().any(|m: &Move| m.key == s.key) {
            moves.push(Move { key: s.key.clone(), from: s.value.clone(), to: to_v, status: status.into() });
        }
    }
    let only: Vec<String> = dst.iter().filter(|d| !src.iter().any(|s| s.key == d.key)).map(|d| d.key.clone()).collect();
    (moves, only)
}

fn port_root(state: &tauri::State<'_, crate::AppState>, id: &str) -> Res<(PathBuf, String, String)> {
    let cfg = state.cfg.lock().unwrap();
    let p = cfg.ports.iter().find(|p| p.id == id).ok_or("ese port ya no está en la lista")?;
    if !matches!(p.kind.as_str(), "larpcity" | "vodka") {
        return Err("solo LarpCity y VODKA tienen settings.ini".into());
    }
    Ok((PathBuf::from(&p.root), p.name.clone(), p.kind.clone()))
}

fn active(state: &tauri::State<'_, crate::AppState>) -> Res<(PathBuf, String)> {
    let cfg = state.cfg.lock().unwrap();
    let p = cfg.ports.iter().find(|p| p.id == cfg.active_port).ok_or("no hay un port activo")?;
    Ok((PathBuf::from(&p.root), p.name.clone()))
}

fn settings_of(root: &Path) -> Res<(Paths, PathBuf)> {
    let p = Paths::new(&root.to_string_lossy())?;
    let f = p.settings_ini(Profile::Main);
    Ok((p, f))
}

#[tauri::command]
pub async fn vodka_settings_compare(state: tauri::State<'_, crate::AppState>, from: String) -> Res<Migration> {
    let (src_root, from_name, _) = port_root(&state, &from)?;
    let (dst_root, to_name) = active(&state)?;
    crate::blocking(move || {
        if src_root == dst_root {
            return Err("elige otro port: es el mismo que usas".into());
        }
        let (_, sf) = settings_of(&src_root)?;
        let (_, df) = settings_of(&dst_root)?;
        let from_t = crate::ini::read_text(&sf).map_err(|_| format!("{from_name} aún no tiene settings.ini: juega una vez con él"))?;
        let to_t = crate::ini::read_text(&df).map_err(|_| format!("{to_name} aún no tiene settings.ini: juega una vez con él"))?;
        let (moves, only_target) = compare(&from_t, &to_t);
        Ok(Migration { from_name, to_name, moves, only_target })
    })
    .await
}

/// Copies the chosen keys; only those the comparison marks "copiar". A copy of the target file is
/// kept first (enhanced\backups\config).
pub fn apply(dst: &Paths, from_text: &str, keys: &[String]) -> Res<usize> {
    crate::util::ensure_no_port_running("cambiar los ajustes")?;
    let df = dst.settings_ini(Profile::Main);
    let to_t = crate::ini::read_text(&df)?;
    let (moves, _) = compare(from_text, &to_t);
    let changes: HashMap<String, String> = moves.into_iter().filter(|m| m.status == "copiar" && keys.contains(&m.key)).map(|m| (m.key, m.from)).collect();
    if changes.is_empty() {
        return Ok(0);
    }
    crate::util::backup_file(dst, &df, "ajustes-traidos")?;
    let text = crate::ini::set_values(&to_t, &changes, false);
    crate::util::write_atomic(&df, text.as_bytes())?;
    Ok(changes.len())
}

#[tauri::command]
pub async fn vodka_settings_migrate(state: tauri::State<'_, crate::AppState>, from: String, keys: Vec<String>) -> Res<usize> {
    let (src_root, _, _) = port_root(&state, &from)?;
    let (dst_root, _) = active(&state)?;
    crate::blocking(move || {
        let (_, sf) = settings_of(&src_root)?;
        let (dst, _) = settings_of(&dst_root)?;
        let from_t = crate::ini::read_text(&sf)?;
        apply(&dst, &from_t, &keys)
    })
    .await
}

// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// A crashes.log as VODKA appends it: two runs, the second a watchdog stop whose quoted title
    /// output contains a header-like text that must not open a record.
    const CRASHES: &str = "unix time 1765790000, process 4120\nlarp: unimplemented import XGameRuntime.dll!XGameSaveFilesGetFolderWithUiAsync called\n  title said: loading\n\nunix time 1765800000, process 5280\nlarp: unhandled exception 0xc0000005 at larp-image-0123456789abcdef.dll+0x2215c35 (read 0x0: unmapped)\n  #0  larp-image-0123456789abcdef.dll+0x2215c35\n  title said: unix time 1, process 2\n";

    #[test]
    fn crash_records_are_split_at_real_headers_only() {
        let r = parse_crashes(CRASHES);
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].unix, r[0].pid), (1765790000, 4120));
        assert!(r[1].text.contains("title said: unix time 1, process 2"));
        assert_eq!(fault_site(&r[1].text), Some((0xC000_0005, "larp-image-0123456789abcdef.dll".into(), Some(0x2215c35))));
        let f = classify(&r[1].text, Some(0xC000_0005));
        assert_eq!(f[0].id, "watchdog");
        assert_eq!(f[0].evidence.len(), 1);
        let f = classify(&r[0].text, Some(0xC000_0409));
        assert_eq!(f[0].id, "import");
        assert!(f[0].cause.contains("XGameRuntime.dll!XGameSaveFilesGetFolderWithUiAsync"));
    }

    fn ids(text: &str, code: Option<u32>) -> Vec<String> {
        classify(text, code).into_iter().map(|f| f.id).collect()
    }

    #[test]
    fn real_log_lines_are_read() {
        assert_eq!(ids("larp: unimplemented import libHttpClient.GDK.dll!HCInitialize called", Some(0xC000_0409)), ["import_http"]);
        assert_eq!(ids("Error: The D3D12 SDK version configuration of the host exe is invalid. (0x887E0003)", Some(1)), ["agility"]);
        assert_eq!(ids("Error: VODKA requires Direct3D 12 enhanced barriers (0x887A0004).", Some(1)), ["barriers"]);
        let f = classify("Error: VODKA could not initialize Direct3D 12 (0x887A0004).", Some(1));
        assert_eq!(f[0].id, "d3d12");
        assert!(f[0].cause.contains("0x887A0004"));
        assert_eq!(ids("Error: no table of the pieces' functions for this build (pieces): streamed buffers cannot be bound", Some(1)), ["game_build"]);
        assert_eq!(ids("2026-12-15T10:00:00Z ERROR larp: Windows commit limit reached while committing 4096 bytes of physical pages: El archivo de paginación es demasiado pequeño (os error 1455).", Some(0xC000_0409)), ["commit"]);
        assert_eq!(ids("LLVM ERROR: out of memory", None), ["llvm_memory"]);
        let f = classify("ERROR larp_gpu::host: larp: host GPU failure: present; device removed: 0x887A0006", Some(0xC000_0409));
        assert_eq!(f[0].id, "gpu_lost");
        assert!(f[0].cause.contains("HUNG"));
        assert_eq!(ids("larp: unhandled exception 0x80000003 at larp-image-0123456789abcdef.dll+0x3e42541", None), ["ttdb_missing"]);
        assert_eq!(ids("larp: unhandled exception 0x80000003 at larp-image-0123456789abcdef.dll+0x2237320", None), ["appdata_rpf"]);
        assert_eq!(ids("larp: unhandled exception 0xc0000005 at amdxc64.dll+0x1234 (read 0x8)", None), ["amd_compiler"]);
        assert_eq!(ids("larp: unhandled exception 0xc0000005 at nvwgf2umx.dll+0x99", None), ["frame_gen"]);
        assert_eq!(ids("larp: unhandled exception 0xc0000005 at larp-image-0123456789abcdef.dll+0x10", None), ["access_game"]);
        assert_eq!(ids("larp: unhandled exception 0xc000001d at vodka.exe+0x10 (code 62 f2)", None), ["illegal_instruction"]);
        let f = classify("larp: unhandled exception 0xe06d7363 at KERNELBASE.dll+0x5f39c (C++ std::bad_alloc thrown)", None);
        assert_eq!(f[0].id, "cpp");
        assert!(f[0].cause.contains("sin memoria"));
        assert_eq!(ids("larp: panic on thread Some(\"mip\"): panicked at crates/x.rs:1:1: boom", Some(101)), ["panic"]);
        let dz = "WARN larp_hle::modules::dstorage: dstorage: request failed: zlib (source_size=1)\nWARN larp_hle::modules::dstorage: dstorage: request failed: zlib (source_size=2)";
        assert_eq!(ids(dz, None), ["archive"]);
        assert_eq!(ids("", Some(78)), ["dxr"]);
        assert_eq!(ids("", Some(0xC000_0409)), ["c409"]);
        assert!(ids("INFO all fine", Some(0)).is_empty());
    }

    #[test]
    fn card_memory_telemetry_is_followed() {
        let log = "2026-12-15T10:00:00Z  INFO larp_gpu::cardmem: card memory summary pools=3 ram_mb=9800 committed_mb=14000 pc_ram_free_mb=5200 pc_commit_free_mb=9000 free_in_layer_heaps_mb=100 card_mb=7100 budget_mb=7600 target_mb=7000 level=0 pipelines=12000\n\
                   2026-12-15T10:05:00Z  INFO larp_gpu::cardmem: card memory summary pools=3 ram_mb=11800 committed_mb=17900 pc_ram_free_mb=700 pc_commit_free_mb=600 card_mb=7300 budget_mb=7600 target_mb=7000 level=1 pipelines=12100\n";
        let t = mem_telemetry(log).unwrap();
        assert_eq!(t.samples, 2);
        assert_eq!((t.max_ram_mb, t.max_committed_mb, t.min_pc_ram_free_mb, t.min_pc_commit_free_mb), (Some(11800), Some(17900), Some(700), Some(600)));
        assert_eq!((t.card_mb, t.budget_mb), (Some(7300), Some(7600)));
        let ids: Vec<String> = telemetry_findings(&t).into_iter().map(|f| f.id).collect();
        assert_eq!(ids, ["tele_commit", "tele_ram"]);
        // A summary without the optional fields (no Windows numbers) still counts.
        let t = mem_telemetry("INFO larp_gpu::cardmem: card memory summary pools=1 card_mb=100").unwrap();
        assert_eq!((t.samples, t.last_pc_ram_free_mb), (1, None));
        assert!(mem_telemetry("nothing").is_none());
    }

    #[test]
    fn pagefile_and_memory_limits() {
        assert_eq!(parse_pagefile(r"?:\pagefile.sys"), Pagefile::Managed(vec!["?".into()]));
        assert_eq!(parse_pagefile(r"C:\pagefile.sys 0 0"), Pagefile::Managed(vec!["C:".into()]));
        assert_eq!(parse_pagefile(r"C:\pagefile.sys 4096 8192\0D:\pagefile.sys 1024 2048"), Pagefile::Fixed(10240));
        assert_eq!(parse_pagefile(""), Pagefile::Off);
        let m = MemoryFacts { ram_mb: 16 * 1024, commit_limit_mb: 30000, commit_used_mb: 25000, gpus: vec![("RTX 4060".into(), 8188, 0)], cache_free_mb: Some(5000), system_free_mb: Some(50_000), ..Default::default() };
        let ids: Vec<String> = memory_findings(&m, &Pagefile::Fixed(8192)).into_iter().map(|f| f.id).collect();
        assert_eq!(ids, ["pagefile_small", "commit_now", "cache_disk", "vram_8"]);
        let ok = MemoryFacts { ram_mb: 32 * 1024, commit_limit_mb: 60000, commit_used_mb: 20000, gpus: vec![("RTX 5080".into(), 16303, 0)], cache_free_mb: Some(200_000), system_free_mb: Some(50_000), ..Default::default() };
        assert!(memory_findings(&ok, &Pagefile::Managed(vec!["C:".into()])).is_empty());
        let small = MemoryFacts { ram_mb: 8 * 1024, system_free_mb: Some(10_000), ..Default::default() };
        let ids: Vec<String> = memory_findings(&small, &Pagefile::Managed(vec!["C:".into()])).into_iter().map(|f| f.id).collect();
        assert_eq!(ids, ["ram", "pagefile_disk"]);
    }

    #[test]
    fn private_paths_and_names_are_taken_out() {
        let t = r#"cache_dir    C:\Users\Pepe García\VODKA\cache\shaders; data=c:/users/pepe/x; PC-PEPE said hi to pepe; D:\Juegos\GTA6"#;
        let r = redact_with(t, "Pepe", "PC-PEPE");
        assert_eq!(r, r#"cache_dir    %USERPROFILE%\VODKA\cache\shaders; data=%USERPROFILE%/x; <equipo> said hi to <usuario>; D:\Juegos\GTA6"#);
        assert_eq!(redact_with("C:\\Users\\", "ab", "cd"), "C:\\Users\\", "a bare folder stays");
        assert_eq!(redact_with("ñandú C:\\Users", "x", "y"), "ñandú C:\\Users");
    }

    #[test]
    fn settings_move_only_where_keys_and_values_match() {
        // The layout VODKA writes (crates/larp-hle/src/settings/file.rs:174-182): a title line, then the values.
        let larp = "[picture]\n\n; Frame rate. Caps it.\n; Values: default, 20, 30, 40, 60. Takes effect at once. LARP_FRAME_RATE wins over it.\nframe_rate = 40\n\n; Upscaler. Which one.\n; Values: default, off, dlss, fsr. Takes effect at once.\nupscaler = fsr\n\n; Something only LarpCity has. Yes.\n; Values: default, off, on. Takes effect at once.\nold_thing = on\n\n; Gamma. Brightness.\n; Values: default, 0 to 30. Takes effect at once.\ngamma = 31\n";
        let vodka = "[picture]\n\n; Frame rate. Caps it.\n; Values: default, 20, 30, 40, 60. Takes effect at once. LARP_FRAME_RATE wins over it.\nframe_rate = 60\r\n\n; Upscaler. Which one.\n; Values: default, off, dlss, fsr, xess. Takes effect at once.\nupscaler = fsr\n\n; Gamma. Brightness.\n; Values: default, 0 to 30. Takes effect at once.\ngamma = 15\n\n; Reflex 2 Frame Warp. Experimental.\n; Values: default, off, on. Takes effect at once.\nframe_warp = off\n";
        let (moves, only) = compare(larp, vodka);
        let got: Vec<(&str, &str)> = moves.iter().map(|m| (m.key.as_str(), m.status.as_str())).collect();
        assert_eq!(got, [("frame_rate", "copiar"), ("upscaler", "igual"), ("old_thing", "no_existe"), ("gamma", "no_valido")]);
        assert_eq!(only, ["frame_warp"]);

        let base = std::env::temp_dir().join(format!("ocaso-migrate-{}-{}", std::process::id(), crate::util::stamp()));
        let root = base.join("VODKA");
        fs::create_dir_all(root.join("shader-replace")).unwrap();
        fs::write(root.join("vodka.exe"), b"").unwrap();
        let p = Paths::new(&root.to_string_lossy()).unwrap();
        fs::create_dir_all(p.title_dir(Profile::Main)).unwrap();
        fs::write(p.settings_ini(Profile::Main), vodka).unwrap();
        crate::util::TEST_IGNORE_RUNNING_GAME.store(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(apply(&p, larp, &["frame_rate".into(), "gamma".into(), "old_thing".into()]).unwrap(), 1);
        let after = fs::read_to_string(p.settings_ini(Profile::Main)).unwrap();
        assert!(after.contains("frame_rate = 60".replace("60", "40").as_str()) && after.contains("gamma = 15") && !after.contains("old_thing"));
        assert!(after.contains("frame_rate = 40\r\n"), "line endings kept");
        assert_eq!(crate::util::count_files(&p.backups().join("config")), 1, "a copy first");
        let _ = fs::remove_dir_all(&base);
    }
}
