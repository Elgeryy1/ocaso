//! Why a VODKA game ended, from what VODKA itself writes: its log (logs\play.log, which Ocaso
//! fills from vodka.exe's output), the crash log (data\7952987A\crashes.log) and its card memory
//! telemetry. Plus the PC's memory as VODKA asks for it (RAM, pagefile, video memory, free disk),
//! an ask-for-help report with private paths taken out, and moving the F10 settings between a
//! LarpCity and a VODKA when the keys are the same. «PC listo» also reads hardware GPU scheduling,
//! the card's ray tracing tier, the room left for VODKA 0.7.7's DirectStorage cache and the graphics
//! driver's age: it explains, it never changes a setting.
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
// «PC listo», beyond memory: GPU scheduling, ray tracing, room for the DirectStorage cache and the
// age of the graphics driver. Only read and explained: Ocaso never changes these settings.
// ---------------------------------------------------------------------------------------------

/// The ray tracing tier a card reports (D3D12_FEATURE_D3D12_OPTIONS5 RaytracingTier: 0 none, 10 is
/// 1.0, 11 is 1.1).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct DxrTier {
    pub adapter: String,
    pub raw: u32,
}

/// VODKA's lighting needs DXR tier 1.1 (launcher pcsetup/dxr.rs TIER_1_1, «Its lighting needs tier 1.1»).
pub const DXR_TIER_1_1: u32 = 11;

pub fn dxr_name(raw: u32) -> String {
    match raw {
        0 => "sin DXR".into(),
        r if r >= 10 => format!("{}.{}", r / 10, r % 10),
        r => format!("desconocido ({r})"),
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct DriverInfo {
    pub name: String,
    pub version: String,
    /// AAAA-MM-DD, as Windows keeps it for the installed driver.
    pub date: String,
    pub age_days: Option<i64>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct PcReady {
    /// HwSchMode in the registry: 2 on, 1 off; None when Windows does not set it.
    pub hags: Option<u32>,
    pub nvidia: bool,
    /// The card VODKA would use (the one with the most video memory) and its tier.
    pub dxr: Option<DxrTier>,
    /// Why the tier could not be read ("" when it was).
    pub dxr_error: String,
    pub drivers: Vec<DriverInfo>,
    /// nvidia-smi's driver version ("591.44"), "" without NVIDIA.
    pub nvidia_driver: String,
    pub cache_free_mb: Option<u64>,
    /// What <cache>\dstorage holds now.
    pub dstorage_mb: Option<u64>,
}

/// A REG_DWORD as `reg query` prints it (`HwSchMode    REG_DWORD    0x2`).
pub fn parse_reg_dword(out: &str, value: &str) -> Option<u32> {
    out.lines().find_map(|l| {
        let rest = l.trim().strip_prefix(value)?.trim_start().strip_prefix("REG_DWORD")?.trim();
        u32::from_str_radix(rest.trim_start_matches("0x"), 16).ok()
    })
}

/// `reg query <key> /s /v <value>`: (subkey, value) for every subkey that has it.
pub fn parse_reg_values(out: &str, value: &str) -> Vec<(String, String)> {
    let mut v = vec![];
    let mut key = String::new();
    for l in out.lines() {
        if l.starts_with("HKEY_") {
            key = l.trim().to_string();
            continue;
        }
        let t = l.trim();
        if let Some(rest) = t.strip_prefix(value) {
            let rest = rest.trim_start();
            if let Some(val) = rest.strip_prefix("REG_SZ").or_else(|| rest.strip_prefix("REG_EXPAND_SZ")) {
                v.push((key.clone(), val.trim().to_string()));
            }
        }
    }
    v
}

/// "10-14-2026" (how Windows writes DriverDate, month first) to (2026, 10, 14).
pub fn parse_driver_date(s: &str) -> Option<(i32, u32, u32)> {
    let p: Vec<&str> = s.trim().split(['-', '/']).collect();
    if p.len() != 3 {
        return None;
    }
    let (m, d, y) = (p[0].parse::<u32>().ok()?, p[1].parse::<u32>().ok()?, p[2].parse::<i32>().ok()?);
    chrono::NaiveDate::from_ymd_opt(y, m, d).map(|_| (y, m, d))
}

/// The display drivers worth judging: the NVIDIA or AMD cards when there is one (an old Intel driver
/// beside them does not run the game), else Intel; never Microsoft's basic adapter or a virtual one.
pub fn pick_drivers(descs: &[(String, String)], dates: &[(String, String)], versions: &[(String, String)], today: chrono::NaiveDate) -> Vec<DriverInfo> {
    let virt = ["microsoft", "virtual", "remote", "parsec", "meta ", "citrix", "vmware", "idd"];
    let mut all: Vec<DriverInfo> = descs
        .iter()
        .filter(|(_, d)| {
            let low = d.to_lowercase();
            !virt.iter().any(|v| low.contains(v)) && ["nvidia", "amd", "radeon", "intel"].iter().any(|v| low.contains(v))
        })
        .map(|(k, d)| {
            let date = dates.iter().find(|(kk, _)| kk == k).and_then(|(_, v)| parse_driver_date(v));
            DriverInfo {
                name: d.clone(),
                version: versions.iter().find(|(kk, _)| kk == k).map(|(_, v)| v.clone()).unwrap_or_default(),
                date: date.map(|(y, m, d)| format!("{y:04}-{m:02}-{d:02}")).unwrap_or_default(),
                age_days: date.and_then(|(y, m, d)| chrono::NaiveDate::from_ymd_opt(y, m, d)).map(|dt| (today - dt).num_days()),
            }
        })
        .collect();
    let big = |d: &DriverInfo| {
        let low = d.name.to_lowercase();
        low.contains("nvidia") || low.contains("amd") || low.contains("radeon")
    };
    if all.iter().any(big) {
        all.retain(big);
    }
    all.dedup_by(|a, b| a.name == b.name && a.version == b.version);
    all
}

/// Only the card the game runs on, when Direct3D said which (the one with the most video memory): a
/// laptop's integrated Radeon or Intel beside an NVIDIA keeps its own, older driver, and that is fine.
pub fn game_card_drivers(mut drivers: Vec<DriverInfo>, adapter: Option<&str>) -> Vec<DriverInfo> {
    if let Some(a) = adapter.map(|a| a.trim().to_lowercase()).filter(|a| !a.is_empty()) {
        if drivers.iter().any(|d| d.name.trim().to_lowercase() == a) {
            drivers.retain(|d| d.name.trim().to_lowercase() == a);
        }
    }
    drivers
}

/// "591.44" to (591, 44).
pub fn nvidia_version(s: &str) -> Option<(u32, u32)> {
    let (a, b) = s.trim().split_once('.')?;
    Some((a.parse().ok()?, b.chars().take(2).collect::<String>().parse().ok()?))
}

/// VODKA's launcher is happy from 572.16 (platform/windows/checks.rs MIN_NVIDIA_DRIVER).
pub const MIN_NVIDIA_DRIVER: (u32, u32) = (572, 16);

const DSTORAGE_FLOOR_MB: u64 = 4 * 1024;
const DSTORAGE_ZLIB_CAP_MB: u64 = 8 * 1024;

/// What the facts say, in plain sentences. Never a change: each fix says where the player does it.
pub fn pc_findings(pc: &PcReady, vodka: bool) -> Vec<Finding> {
    let mut v = vec![];
    if pc.nvidia && pc.hags == Some(1) {
        v.push(finding(
            "hags_off",
            "warn",
            "La programación de GPU acelerada por hardware (HAGS) está apagada en Windows: sin ella la generación de fotogramas de DLSS no funciona.".into(),
            &["Si quieres generación de fotogramas, actívala en Configuración de Windows > Sistema > Pantalla > Gráficos > Configuración predeterminada de gráficos, y reinicia el PC.", "Ocaso no cambia este ajuste por ti."],
            Some("graficos"),
        ));
    }
    if let Some(t) = &pc.dxr {
        if t.raw < DXR_TIER_1_1 {
            let cause = if t.raw == 0 {
                format!("{} no ofrece trazado de rayos por hardware (DirectX Raytracing): la iluminación de VODKA necesita DXR 1.1.", t.adapter)
            } else {
                format!("{} solo llega a DXR {}: la iluminación de VODKA necesita DXR 1.1.", t.adapter, dxr_name(t.raw))
            };
            v.push(finding("dxr_tier", "fail", cause, &[DRIVER, "Hace falta una NVIDIA RTX 20 o más nueva, o una Radeon RX 6000 o más nueva."], None));
        }
    }
    if let Some((a, b)) = nvidia_version(&pc.nvidia_driver) {
        if (a, b) < MIN_NVIDIA_DRIVER {
            v.push(finding(
                "driver_nvidia_old",
                "warn",
                format!("Tu controlador de NVIDIA es el {}: VODKA pide el {}.{:02} o más nuevo para DLSS 4 y la generación de fotogramas, y con él hay menos reinicios del controlador.", pc.nvidia_driver, MIN_NVIDIA_DRIVER.0, MIN_NVIDIA_DRIVER.1),
                &[DRIVER],
                None,
            ));
        }
    }
    for d in &pc.drivers {
        match d.age_days {
            Some(n) if n > 365 => v.push(finding("driver_old", "warn", format!("El controlador de {} es del {} (hace {} meses): VODKA recibe arreglos pensando en controladores recientes.", d.name, d.date, n / 30), &[DRIVER], None)),
            Some(n) if n > 180 => v.push(finding("driver_aging", "info", format!("El controlador de {} es del {}, de hace {} meses: si notas fallos gráficos, actualízalo.", d.name, d.date, n / 30), &[DRIVER], None)),
            _ => {}
        }
    }
    if vodka {
        if let Some(free) = pc.cache_free_mb {
            let gb = free / 1024;
            if free < DSTORAGE_FLOOR_MB {
                v.push(finding(
                    "dstorage_full",
                    "warn",
                    format!("En el disco de la caché quedan {gb} GB: VODKA deja de guardar su caché de DirectStorage con menos de 4 GB libres, y descomprime otra vez los archivos del juego en cada partida (cargas más lentas y tirones)."),
                    &["Libera espacio en ese disco: la caché de DirectStorage guarda hasta 8 GB de datos ya descomprimidos y siempre deja 4 GB libres."],
                    Some("rendimiento"),
                ));
            } else if free < DSTORAGE_FLOOR_MB + DSTORAGE_ZLIB_CAP_MB {
                v.push(finding(
                    "dstorage_room",
                    "info",
                    format!("La caché de DirectStorage de VODKA (0.7.7 o posterior) guarda hasta 8 GB y siempre deja 4 GB libres: con {gb} GB libres en ese disco no tiene sitio para llenarse del todo."),
                    &["Si las cargas van lentas, libera espacio en el disco de la caché."],
                    None,
                ));
            }
        }
    }
    v
}

fn reg_output(args: &[&str]) -> String {
    crate::util::hidden_command("reg").args(args).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}

fn dir_mb(dir: &Path) -> Option<u64> {
    let rd = fs::read_dir(dir).ok()?;
    Some(rd.flatten().filter_map(|e| e.metadata().ok()).filter(|m| m.is_file()).map(|m| m.len()).sum::<u64>() / 1_048_576)
}

pub fn pc_ready(paths: &Paths, cache_free_mb: Option<u64>) -> PcReady {
    const GPU_CLASS: &str = r"HKLM\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let hw = crate::system::hardware();
    let hags = parse_reg_dword(&reg_output(&["query", r"HKLM\SYSTEM\CurrentControlSet\Control\GraphicsDrivers", "/v", "HwSchMode"]), "HwSchMode");
    let descs = parse_reg_values(&reg_output(&["query", GPU_CLASS, "/s", "/v", "DriverDesc"]), "DriverDesc");
    let dates = parse_reg_values(&reg_output(&["query", GPU_CLASS, "/s", "/v", "DriverDate"]), "DriverDate");
    let versions = parse_reg_values(&reg_output(&["query", GPU_CLASS, "/s", "/v", "DriverVersion"]), "DriverVersion");
    let (dxr, dxr_error) = match dxr_tier() {
        Ok(t) => (Some(t), String::new()),
        Err(e) => (None, e),
    };
    let drivers = game_card_drivers(pick_drivers(&descs, &dates, &versions, chrono::Local::now().date_naive()), dxr.as_ref().map(|t| t.adapter.as_str()));
    PcReady {
        hags,
        nvidia: hw.nvidia,
        dxr,
        dxr_error,
        drivers,
        nvidia_driver: hw.gpus.first().map(|g| g.driver.clone()).unwrap_or_default(),
        cache_free_mb,
        dstorage_mb: dir_mb(&paths.cache().join("dstorage")),
    }
}

/// The tier, read once per run (it means making a Direct3D 12 device, like VODKA's launcher does).
pub fn dxr_tier() -> Res<DxrTier> {
    static ONCE: std::sync::OnceLock<Result<DxrTier, String>> = std::sync::OnceLock::new();
    ONCE.get_or_init(dxr::query).clone()
}

#[cfg(windows)]
mod dxr {
    //! DXGI lists the cards, D3D12 makes a device on the one with the most video memory and answers
    //! D3D12_FEATURE_D3D12_OPTIONS5. Called through the DLLs' own exports and COM tables (windows-sys
    //! has no COM methods): every object is released, the libraries stay loaded (D3D12 is not meant
    //! to be unloaded).
    use super::DxrTier;
    use std::ffi::c_void;

    #[repr(C)]
    struct Guid(u32, u16, u16, [u8; 8]);
    const IID_IDXGI_FACTORY1: Guid = Guid(0x770a_ae78, 0xf26f, 0x4dba, [0xa8, 0x29, 0x25, 0x3c, 0x83, 0xd1, 0xb3, 0x87]);
    const IID_ID3D12_DEVICE: Guid = Guid(0x1898_19f1, 0x1db6, 0x4b57, [0xbe, 0x54, 0x18, 0x21, 0x33, 0x9b, 0x85, 0xf7]);
    const D3D_FEATURE_LEVEL_12_0: i32 = 0xc000;
    const D3D12_FEATURE_D3D12_OPTIONS5: i32 = 27;
    const DXGI_ADAPTER_FLAG_SOFTWARE: u32 = 2;

    #[repr(C)]
    struct AdapterDesc1 {
        description: [u16; 128],
        vendor_id: u32,
        device_id: u32,
        sub_sys_id: u32,
        revision: u32,
        dedicated_video_memory: usize,
        dedicated_system_memory: usize,
        shared_system_memory: usize,
        luid_low: u32,
        luid_high: i32,
        flags: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct Options5 {
        srv_only_tiled_resource_tier3: i32,
        render_passes_tier: i32,
        raytracing_tier: i32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    }

    type CreateFactory = unsafe extern "system" fn(*const Guid, *mut *mut c_void) -> i32;
    type CreateDevice = unsafe extern "system" fn(*mut c_void, i32, *const Guid, *mut *mut c_void) -> i32;
    type Release = unsafe extern "system" fn(*mut c_void) -> u32;
    type EnumAdapters1 = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32;
    type GetDesc1 = unsafe extern "system" fn(*mut c_void, *mut AdapterDesc1) -> i32;
    type CheckFeatureSupport = unsafe extern "system" fn(*mut c_void, i32, *mut c_void, u32) -> i32;

    /// The `idx`th entry of a COM object's table.
    unsafe fn method(obj: *mut c_void, idx: usize) -> *const c_void {
        unsafe { *(*(obj as *const *const *const c_void)).add(idx) }
    }

    unsafe fn release(obj: *mut c_void) {
        if !obj.is_null() {
            let f: Release = unsafe { std::mem::transmute(method(obj, 2)) };
            unsafe { f(obj) };
        }
    }

    unsafe fn export(dll: &str, name: &[u8]) -> Result<*mut c_void, String> {
        let wide: Vec<u16> = dll.encode_utf16().chain([0]).collect();
        let m = unsafe { LoadLibraryW(wide.as_ptr()) };
        if m.is_null() {
            return Err(format!("Windows no tiene {dll}"));
        }
        let f = unsafe { GetProcAddress(m, name.as_ptr()) };
        if f.is_null() {
            return Err(format!("{dll} no tiene {}", String::from_utf8_lossy(&name[..name.len() - 1])));
        }
        Ok(f)
    }

    pub fn query() -> Result<DxrTier, String> {
        unsafe {
            let create_factory: CreateFactory = std::mem::transmute(export("dxgi.dll", b"CreateDXGIFactory1\0")?);
            let create_device: CreateDevice = std::mem::transmute(export("d3d12.dll", b"D3D12CreateDevice\0")?);
            let mut factory: *mut c_void = std::ptr::null_mut();
            let hr = create_factory(&IID_IDXGI_FACTORY1, &mut factory);
            if hr < 0 || factory.is_null() {
                return Err(format!("DXGI no respondió (0x{:08X})", hr as u32));
            }
            let enum_adapters: EnumAdapters1 = std::mem::transmute(method(factory, 12));
            // (video memory, name, adapter) of each real card
            let mut cards: Vec<(usize, String, *mut c_void)> = vec![];
            for i in 0..16u32 {
                let mut adapter: *mut c_void = std::ptr::null_mut();
                if enum_adapters(factory, i, &mut adapter) < 0 || adapter.is_null() {
                    break;
                }
                let get_desc: GetDesc1 = std::mem::transmute(method(adapter, 10));
                let mut desc: AdapterDesc1 = std::mem::zeroed();
                if get_desc(adapter, &mut desc) < 0 || desc.flags & DXGI_ADAPTER_FLAG_SOFTWARE != 0 {
                    release(adapter);
                    continue;
                }
                let end = desc.description.iter().position(|c| *c == 0).unwrap_or(128);
                cards.push((desc.dedicated_video_memory, String::from_utf16_lossy(&desc.description[..end]).trim().to_string(), adapter));
            }
            release(factory);
            cards.sort_by(|a, b| b.0.cmp(&a.0));
            let mut result = Err("no hay ninguna gráfica con Direct3D 12".to_string());
            if let Some((_, name, adapter)) = cards.first() {
                let mut device: *mut c_void = std::ptr::null_mut();
                let hr = create_device(*adapter, D3D_FEATURE_LEVEL_12_0, &IID_ID3D12_DEVICE, &mut device);
                result = if hr < 0 || device.is_null() {
                    Err(format!("{name} no pudo crear un dispositivo Direct3D 12 (0x{:08X})", hr as u32))
                } else {
                    let check: CheckFeatureSupport = std::mem::transmute(method(device, 13));
                    let mut o = Options5::default();
                    let hr = check(device, D3D12_FEATURE_D3D12_OPTIONS5, (&raw mut o).cast(), std::mem::size_of::<Options5>() as u32);
                    release(device);
                    if hr < 0 {
                        Err(format!("{name} no respondió sobre el trazado de rayos (0x{:08X})", hr as u32))
                    } else {
                        Ok(DxrTier { adapter: name.clone(), raw: o.raytracing_tier.max(0) as u32 })
                    }
                };
            }
            for (_, _, a) in cards {
                release(a);
            }
            result
        }
    }
}

#[cfg(not(windows))]
mod dxr {
    pub fn query() -> Result<super::DxrTier, String> {
        Err("solo en Windows".into())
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
    /// Memory checks and, after them, the «PC listo» ones (pc_findings): the page shows them together.
    pub memory_findings: Vec<Finding>,
    pub pc: PcReady,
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
    d.pc = pc_ready(paths, d.memory.cache_free_mb);
    d.memory_findings.extend(pc_findings(&d.pc, paths.vodka));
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

    #[test]
    fn registry_answers_are_read() {
        let hags = "\r\nHKEY_LOCAL_MACHINE\\SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers\r\n    HwSchMode    REG_DWORD    0x2\r\n";
        assert_eq!(parse_reg_dword(hags, "HwSchMode"), Some(2));
        assert_eq!(parse_reg_dword("ERROR: El sistema no puede encontrar la clave", "HwSchMode"), None);
        let class = "\r\nHKEY_LOCAL_MACHINE\\SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}\\0000\r\n    DriverDate    REG_SZ    10-14-2026\r\n\r\nHKEY_LOCAL_MACHINE\\SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}\\0001\r\n    DriverDate    REG_SZ    3-2-2024\r\n\r\nFin de la búsqueda: 2 coincidencias encontradas.\r\n";
        let dates = parse_reg_values(class, "DriverDate");
        assert_eq!(dates.len(), 2);
        assert!(dates[0].0.ends_with("\\0000") && dates[0].1 == "10-14-2026");
        assert_eq!(parse_driver_date("10-14-2026"), Some((2026, 10, 14)));
        assert_eq!(parse_driver_date("14-10-2026"), None);
        let k = |n: &str| format!("HKEY_LOCAL_MACHINE\\x\\{n}");
        let descs = vec![(k("0000"), "NVIDIA GeForce RTX 4070".to_string()), (k("0001"), "Intel(R) UHD Graphics 770".into()), (k("0002"), "Microsoft Basic Display Adapter".into()), (k("0003"), "Parsec Virtual Display Adapter".into())];
        let dates = vec![(k("0000"), "10-14-2026".to_string()), (k("0001"), "3-2-2024".into())];
        let vers = vec![(k("0000"), "32.0.15.9144".to_string())];
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
        let d = pick_drivers(&descs, &dates, &vers, today);
        assert_eq!(d, [DriverInfo { name: "NVIDIA GeForce RTX 4070".into(), version: "32.0.15.9144".into(), date: "2026-10-14".into(), age_days: Some(66) }], "the old Intel beside an NVIDIA does not count");
        let only_intel = pick_drivers(&descs[1..], &dates, &vers, today);
        assert_eq!((only_intel.len(), only_intel[0].age_days.unwrap() > 365), (1, true));
        // a laptop: integrated Radeon with an old driver beside the NVIDIA the game runs on
        let laptop = vec![
            DriverInfo { name: "AMD Radeon(TM) 890M Graphics".into(), version: String::new(), date: "2025-06-26".into(), age_days: Some(541) },
            DriverInfo { name: "NVIDIA GeForce RTX 5070 Laptop GPU".into(), version: String::new(), date: "2026-11-28".into(), age_days: Some(21) },
        ];
        let game = game_card_drivers(laptop.clone(), Some("NVIDIA GeForce RTX 5070 Laptop GPU"));
        assert_eq!(game.len(), 1);
        assert!(game[0].name.contains("NVIDIA"));
        assert_eq!(game_card_drivers(laptop.clone(), None).len(), 2, "without Direct3D's answer, both count");
        assert_eq!(game_card_drivers(laptop, Some("Otra")).len(), 2);
    }

    #[test]
    fn pc_ready_findings_say_what_to_do() {
        let ids = |pc: &PcReady, vodka: bool| pc_findings(pc, vodka).into_iter().map(|f| f.id).collect::<Vec<_>>();
        let good = PcReady { hags: Some(2), nvidia: true, dxr: Some(DxrTier { adapter: "RTX 4070".into(), raw: 11 }), nvidia_driver: "591.44".into(), cache_free_mb: Some(200_000), drivers: vec![DriverInfo { name: "NVIDIA".into(), version: String::new(), date: "2026-10-14".into(), age_days: Some(66) }], ..Default::default() };
        assert!(ids(&good, true).is_empty());
        let bad = PcReady {
            hags: Some(1),
            dxr: Some(DxrTier { adapter: "GTX 1080".into(), raw: 10 }),
            nvidia_driver: "566.36".into(),
            cache_free_mb: Some(3000),
            drivers: vec![DriverInfo { name: "NVIDIA GeForce GTX 1080".into(), version: String::new(), date: "2025-01-01".into(), age_days: Some(717) }],
            ..good.clone()
        };
        assert_eq!(ids(&bad, true), ["hags_off", "dxr_tier", "driver_nvidia_old", "driver_old", "dstorage_full"]);
        let f = pc_findings(&bad, true);
        assert!(f[1].cause.contains("DXR 1.0") && f[1].cause.contains("1.1"));
        assert!(f[0].fixes.iter().any(|x| x.contains("no cambia")), "it says Ocaso does not change it");
        // LarpCity: no DirectStorage cache note; HAGS only matters on NVIDIA (DLSS frame generation)
        assert_eq!(ids(&bad, false), ["hags_off", "dxr_tier", "driver_nvidia_old", "driver_old"]);
        assert!(!ids(&PcReady { nvidia: false, ..bad.clone() }, false).contains(&"hags_off".to_string()));
        assert_eq!(ids(&PcReady { cache_free_mb: Some(9000), ..good.clone() }, true), ["dstorage_room"]);
        assert_eq!(ids(&PcReady { dxr: Some(DxrTier { adapter: "x".into(), raw: 0 }), ..good.clone() }, true), ["dxr_tier"]);
        assert_eq!(dxr_name(11), "1.1");
        assert_eq!(dxr_name(12), "1.2");
        assert_eq!(nvidia_version("572.16"), Some((572, 16)));
    }

    /// The real card of this PC (makes one Direct3D 12 device).
    #[test]
    #[ignore = "creates a Direct3D 12 device on this PC's graphics card"]
    fn real_dxr_tier() {
        println!("{:?}", dxr_tier());
        let root = std::env::temp_dir().join(format!("ocaso-pc-listo-{}", std::process::id()));
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::create_dir_all(root.join("data")).unwrap();
        fs::write(root.join("bin").join("larp.exe"), b"MZ").unwrap();
        let pc = pc_ready(&Paths::new(&root.to_string_lossy()).unwrap(), Some(50_000));
        println!("{pc:#?}");
        for f in pc_findings(&pc, true) {
            println!("{} {}: {}", f.severity, f.id, f.cause);
        }
        let _ = fs::remove_dir_all(&root);
    }
}
