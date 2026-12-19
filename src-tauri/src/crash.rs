//! When the game closes on its own: what happened, in one sentence, and what to try.
//! And the safe mode: one launch with no mods at all, nothing uninstalled.
//!
//! With VODKA, safe mode also turns its experimental picture options off for that game
//! (Frame Warp, Neural Rendering and the rain fix in settings.ini) and puts back afterwards exactly
//! what the player had, unless they changed it themselves meanwhile.
//!
//! The explanation only uses what Ocaso saw: the exit code Windows gave, how long the game ran,
//! LarpCity's or VODKA's own log (logs\play.log) and the mods that were in. When none of that
//! says why, it says so and offers the safe mode and a report for whoever helps.

use crate::perf::LogReport;
use crate::util::{err, Paths, Profile, Res};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct Crash {
    /// "El juego se cerró al abrirse"
    pub title: String,
    /// The likely cause, in plain words.
    pub cause: String,
    /// What to try, in order: safe | graphics | heavy | ports | diagnose | help | mods
    pub fixes: Vec<String>,
    /// Up to three lines of the log that point at it.
    pub evidence: Vec<String>,
    /// The mods that were in.
    pub mods: Vec<String>,
}

pub struct Ended<'a> {
    pub code: Option<i32>,
    pub seconds: i64,
    pub report: &'a LogReport,
    pub mods: &'a [String],
    pub safe: bool,
    /// Ocaso itself closed it (a button the player pressed).
    pub closed_by_ocaso: bool,
    pub vodka: bool,
    pub gpu_temp_max: Option<f64>,
    /// What VISE wrote about a mod that failed during this game (vise_fault).
    pub mod_fault: Option<&'a ModFault>,
}

/// An error VISE wrote in its own log (vise.log, beside the exe) during the game, and the mod it
/// seems to come from: VISE's errors are not in the port's log, so without this the card could only
/// say «the log doesn't say why».
#[derive(Clone, Debug, PartialEq)]
pub struct ModFault {
    /// The mod named in or right next to the error, when one of the mods that were in matches.
    pub name: Option<String>,
    /// The error line and, when it named the mod, the line that did.
    pub lines: Vec<String>,
}

/// vise.log's first error from this game. `started`: when the game was launched (Unix seconds); a
/// log last written before that is from another game.
pub fn vise_fault(p: &Paths, started: i64, mods: &[String]) -> Option<ModFault> {
    let f = crate::tienda::exe_dir(p).join("vise.log");
    let written = fs::metadata(&f).ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64;
    if written < started {
        return None;
    }
    read_vise(&String::from_utf8_lossy(&fs::read(&f).ok()?), mods)
}

fn is_fault(l: &str) -> bool {
    let low = l.to_lowercase();
    low.starts_with("[error]") && ["fault", "exception", "access_violation", "access violation", "crash", "runtime error", "stack overflow"].iter().any(|w| low.contains(w))
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

/// The mod a VISE log line talks about: its «[Tag]», its «name:» at the start, or a script or plugin
/// file it names, matched against the names of the mods that were in.
fn mod_in<'m>(line: &str, mods: &'m [String]) -> Option<&'m String> {
    let body = line.trim();
    let body = body.strip_prefix('[').and_then(|b| b.split_once(']')).map(|(lvl, rest)| if matches!(lvl, "INFO" | "WARN" | "ERROR" | "DEBUG") { rest.trim() } else { body }).unwrap_or(body);
    // VISE's own timing notes name whatever was slow, not what failed
    if body.starts_with("perf hitch") {
        return None;
    }
    let mut found: Vec<String> = vec![];
    if let Some(tag) = body.strip_prefix('[').and_then(|b| b.split_once(']')).map(|(t, _)| t) {
        found.push(norm(tag));
    }
    if let Some((head, _)) = body.split_once(':') {
        if head.chars().count() <= 30 {
            found.push(norm(head));
        }
    }
    for w in body.split(|c: char| c.is_whitespace() || matches!(c, '\'' | '"' | '\\' | '/' | '(' | ')')) {
        // «nofilter.luau:12:» — a line number after the file
        let w = w.split(':').next().unwrap_or(w);
        if let Some((stem, _)) = w.rsplit_once('.').filter(|(_, ext)| matches!(ext.to_lowercase().as_str(), "luau" | "asi" | "dll")) {
            found.push(norm(stem));
        }
    }
    found.retain(|f| f.len() >= 3 && f != "vise");
    mods.iter().filter(|m| !norm(m).is_empty()).find(|m| {
        let n = norm(m);
        found.iter().any(|f| n.contains(f.as_str()) || f.contains(n.as_str()))
    })
}

pub fn read_vise(text: &str, mods: &[String]) -> Option<ModFault> {
    let lines: Vec<&str> = text.lines().collect();
    let i = lines.iter().position(|l| is_fault(l))?;
    let fault = lines[i].trim().to_string();
    // the error itself, then what the next lines say (a mod reacting to its own failure), then the line before
    let around = [Some(i), lines.get(i + 1).map(|_| i + 1), lines.get(i + 2).map(|_| i + 2), i.checked_sub(1)];
    for j in around.into_iter().flatten() {
        if let Some(m) = mod_in(lines[j], mods) {
            let mut v = vec![fault.clone()];
            if j != i {
                v.push(lines[j].trim().to_string());
            }
            return Some(ModFault { name: Some(m.clone()), lines: v });
        }
    }
    Some(ModFault { name: None, lines: vec![fault] })
}

fn lines_with<'a>(r: &'a LogReport, needles: &[&str]) -> Vec<&'a String> {
    r.errors
        .iter()
        .chain(r.warnings.iter())
        .chain(r.last_lines.iter())
        .filter(|l| {
            let low = l.to_lowercase();
            needles.iter().any(|n| low.contains(n))
        })
        .collect()
}

fn short(l: &str) -> String {
    // the log's time stamp goes; the rest stays as LarpCity wrote it
    let l = l.trim();
    let l = match l.split_once(' ') {
        Some((first, rest)) if first.len() >= 19 && first.as_bytes()[4] == b'-' => rest.trim(),
        _ => l,
    };
    if l.chars().count() > 220 { l.chars().take(220).collect::<String>() + "…" } else { l.to_string() }
}

/// None when the game ended normally (the player quit, or Ocaso closed it).
pub fn explain(e: &Ended) -> Option<Crash> {
    if e.closed_by_ocaso {
        return None;
    }
    let r = e.report;
    let ended_itself = r.exit_line.contains("title: ending") || r.exit_line.starts_with("exit 0");
    let panics = lines_with(r, &["panicked"]);
    if panics.is_empty() && (e.code == Some(0) || ended_itself) {
        return None;
    }
    let code = e.code.map(|c| c as u32);
    let title = if e.seconds < 90 {
        "El juego se cerró al abrirse".to_string()
    } else {
        let m = (e.seconds as f64 / 60.0).round() as i64;
        format!("El juego se cerró solo a los {m} min")
    };
    let has_mods = !e.mods.is_empty() && !e.safe;
    let mut fixes: Vec<&str> = vec![];
    let mut evidence: Vec<&String> = vec![];
    let cause: String;

    if e.vodka {
        if let Some(c) = explain_vodka(e, &title, has_mods) {
            return Some(c);
        }
    }
    let gpu = lines_with(r, &["device removed", "device_removed", "device hung", "device_hung", "device lost", "device_lost", "dxgi_error"]);
    let memory = lines_with(r, &["out of memory", "outofmemory", "e_outofmemory", "allocation failed", "failed to allocate", "not enough memory"]);
    if matches!(code, Some(0xC000_0135) | Some(0xC000_0139) | Some(0xC000_007B) | Some(0xC000_0142)) {
        cause = if e.vodka {
            "Windows no encontró una pieza que VODKA necesita para arrancar, o una no es de la versión correcta.".into()
        } else {
            "Windows no encontró una pieza que el juego necesita para arrancar, o una no es de la versión correcta.".into()
        };
        if has_mods {
            fixes.push("safe");
        }
        fixes.extend(["ports", "diagnose"]);
    } else if !gpu.is_empty() {
        let hot = e.gpu_temp_max.is_some_and(|t| t >= 85.0);
        cause = if hot {
            format!("La tarjeta gráfica dejó de responder y estaba muy caliente ({} °C). Bájale los gráficos y mira que el PC respire bien.", e.gpu_temp_max.unwrap().round())
        } else {
            "La tarjeta gráfica dejó de responder. Suele pasar con los gráficos muy altos para tu tarjeta, o con un controlador de la gráfica que falla.".into()
        };
        evidence = gpu;
        fixes.push("graphics");
        if has_mods {
            fixes.push("safe");
        }
    } else if !memory.is_empty() || matches!(code, Some(0xC000_0017) | Some(0xC000_012D)) {
        cause = "El PC se quedó sin memoria. Cierra programas que no uses mientras juegas (navegador, otros juegos) o baja los gráficos.".into();
        evidence = memory;
        fixes.extend(["heavy", "graphics"]);
    } else if let Some(f) = e.mod_fault.filter(|_| has_mods) {
        match &f.name {
            Some(n) => {
                cause = format!("Falló el mod {n}: VISE apunta un error suyo justo antes de que el juego se cerrara. Quítalo en «tienda» o juega sin mods para comprobarlo.");
                fixes.extend(["mods", "safe"]);
            }
            None => {
                cause = "Falló un mod de VISE: su registro apunta un error justo antes de que el juego se cerrara. Lo primero es probar sin mods, sin quitar nada.".into();
                fixes.extend(["safe", "mods"]);
            }
        }
        evidence = f.lines.iter().collect();
    } else if !panics.is_empty() {
        cause = if has_mods {
            "El juego tuvo un fallo interno. Con mods puestos, lo primero es probar sin ellos.".into()
        } else if e.vodka {
            "VODKA tuvo un fallo interno. Mira si hay una versión nueva en «ports» y, si sigue, pide ayuda con el informe.".into()
        } else {
            "LarpCity tuvo un fallo interno. Mira si hay una versión nueva en «ports» y, si sigue, pide ayuda con el informe.".into()
        };
        evidence = panics;
        if has_mods {
            fixes.push("safe");
        }
        fixes.push("ports");
    } else if has_mods {
        cause = format!("El registro del juego no dice por qué. Tenías {} {}: lo primero es probar sin mods, sin quitar nada.", e.mods.len(), if e.mods.len() == 1 { "mod puesto" } else { "mods puestos" });
        fixes.push("safe");
        fixes.push("diagnose");
    } else {
        cause = "El registro del juego no dice por qué. La comprobación de Ocaso mira la instalación, la gráfica y Windows.".into();
        fixes.push("diagnose");
    }
    let mut cause = cause;
    if e.safe {
        cause = format!("{cause} Ha pasado también sin mods, así que no es cosa de un mod.");
    }
    fixes.push("help");
    let mut ev: Vec<String> = vec![];
    for l in evidence.into_iter().chain(r.errors.iter().rev()) {
        let s = short(l);
        if !ev.contains(&s) {
            ev.push(s);
        }
        if ev.len() == 3 {
            break;
        }
    }
    Some(Crash { title, cause, fixes: fixes.into_iter().map(String::from).collect(), evidence: ev, mods: if e.safe { vec![] } else { e.mods.to_vec() } })
}

/// VODKA's own messages (vodka_diag::classify): the cause it names and Ocaso's buttons for it.
/// None when its log says nothing known, and the general reading takes over.
fn explain_vodka(e: &Ended, title: &str, has_mods: bool) -> Option<Crash> {
    let r = e.report;
    let text: String = r.errors.iter().chain(r.warnings.iter()).chain(r.last_lines.iter()).map(|l| format!("{l}\n")).collect();
    let found = crate::vodka_diag::classify(&text, e.code.map(|c| c as u32));
    let first = found.into_iter().find(|f| f.severity != "info" && !matches!(f.id.as_str(), "unknown" | "c409"))?;
    let mut fixes: Vec<String> = vec![];
    if has_mods {
        fixes.push("safe".into());
    }
    let page = match first.page.as_deref() {
        Some("graficos") => Some("graphics"),
        Some("rendimiento") => Some("heavy"),
        Some("ports") => Some("ports"),
        Some("diagnostico") => Some("diagnose"),
        _ => None,
    };
    if let Some(p) = page {
        fixes.push(p.into());
    }
    // The card asks for VODKA's full reading (what to do, the crash log, memory) with this one.
    fixes.push("vodka".into());
    if !fixes.iter().any(|f| f == "diagnose") {
        fixes.push("diagnose".into());
    }
    fixes.push("help".into());
    let mut cause = first.cause.clone();
    if e.safe {
        cause = format!("{cause} Ha pasado también sin mods, así que no es cosa de un mod.");
    }
    Some(Crash { title: title.to_string(), cause, fixes, evidence: first.evidence.into_iter().take(3).collect(), mods: if e.safe { vec![] } else { e.mods.to_vec() } })
}

/// After a safe-mode game that ended well, when the one before had crashed with mods in.
pub fn verdict(safe_ok: bool, before: Option<&Crash>) -> Option<String> {
    let c = before?;
    if !safe_ok || c.mods.is_empty() {
        return None;
    }
    Some(format!(
        "Sin mods el juego ha ido bien: el fallo venía de un mod. Tenías {}. Quita el último que pusiste y vuelve a jugar; si sigue, quita otro.",
        c.mods.join(", ")
    ))
}

// ---------- safe mode: the store's files beside the exe, set aside for one game ----------

fn aside_dir(p: &Paths) -> PathBuf {
    p.enhanced().join("modo-seguro")
}

fn aside_list(p: &Paths) -> PathBuf {
    aside_dir(p).join("apartados.json")
}

/// Moves every file the store put beside the exe out of the way. Library mods are not touched:
/// the launch simply places none. `restore` puts everything back.
pub fn set_aside(p: &Paths) -> Res<Vec<String>> {
    restore(p)?;
    if p.vodka {
        vodka_safe_settings(p)?;
    }
    let exe = crate::tienda::exe_dir(p);
    let dir = aside_dir(p);
    let mut moved: Vec<(String, String)> = vec![];
    let mut names = vec![];
    for i in crate::tienda::installed(p) {
        let mut any = false;
        for rel in &i.placed {
            let from = exe.join(rel);
            if !from.is_file() {
                continue;
            }
            let to = dir.join("archivos").join(rel);
            fs::create_dir_all(to.parent().unwrap()).map_err(err("apartar los mods"))?;
            if let Err(e) = fs::rename(&from, &to) {
                // put back what was already moved before giving up
                let _ = write_list(p, &moved);
                let _ = restore(p);
                return Err(format!("no se pudo apartar {rel}: {e}"));
            }
            moved.push((i.id.clone(), rel.clone()));
            write_list(p, &moved)?;
            any = true;
        }
        if any {
            names.push(i.name.clone());
        }
    }
    Ok(names)
}

fn write_list(p: &Paths, v: &[(String, String)]) -> Res<()> {
    fs::create_dir_all(aside_dir(p)).map_err(err("apartar los mods"))?;
    fs::write(aside_list(p), serde_json::to_vec_pretty(v).unwrap()).map_err(err("apartar los mods"))
}

/// Puts back what safe mode set aside (after the game, and at every start in case Ocaso was
/// closed while playing). A mod removed meanwhile does not come back.
pub fn restore(p: &Paths) -> Res<()> {
    let settings = restore_vodka_settings(p);
    let mods = restore_mods(p);
    settings.and(mods)
}

fn restore_mods(p: &Paths) -> Res<()> {
    let Ok(text) = fs::read_to_string(aside_list(p)) else { return Ok(()) };
    let list: Vec<(String, String)> = serde_json::from_str(&text).unwrap_or_default();
    let still: Vec<String> = crate::tienda::installed(p).into_iter().map(|i| i.id).collect();
    let exe = crate::tienda::exe_dir(p);
    let dir = aside_dir(p).join("archivos");
    let mut left = vec![];
    for (id, rel) in list {
        let from = dir.join(&rel);
        let to = exe.join(&rel);
        if !from.is_file() {
            continue;
        }
        if !still.contains(&id) || to.exists() {
            // removed from the store meanwhile, or something new is there: the copy stays aside
            continue;
        }
        if let Some(parent) = to.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if fs::rename(&from, &to).is_err() {
            left.push((id, rel));
        }
    }
    if left.is_empty() {
        let _ = fs::remove_file(aside_list(p));
        Ok(())
    } else {
        write_list(p, &left)?;
        Err("algunos mods no se pudieron volver a poner tras el modo seguro: cierra el juego y vuelve a abrir Ocaso".into())
    }
}

// ---------- safe mode with VODKA: its experimental options off for one game ----------

/// The experimental picture options VODKA 0.7.5 keeps in settings.ini, all off by default and with
/// no variable that overrides the file (crates/larp-game/src/settings.rs:532-540 neural_rendering,
/// :582-590 frame_warp, :815-823 rain_fix). VODKA reads a key in any section and the last valid
/// line wins (crates/larp-hle/src/settings.rs:477-540), so the value is set where the key is.
pub const VODKA_EXPERIMENTAL: [&str; 3] = ["frame_warp", "neural_rendering", "rain_fix"];
const SAFE_VALUE: &str = "off";

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Changed {
    file: String,
    key: String,
    /// The value the player had; None when the file did not have the key (the line is taken out).
    before: Option<String>,
}

fn vodka_list(p: &Paths) -> PathBuf {
    aside_dir(p).join("ajustes-vodka.json")
}

fn last_value(text: &str, key: &str) -> Option<String> {
    crate::ini::parse_settings(text).into_iter().rev().find(|o| o.key == key).map(|o| o.value)
}

/// Sets the experimental options off in every settings.ini of this VODKA that has them on (main,
/// sandbox and co-op), noting what each had first.
pub fn vodka_safe_settings(p: &Paths) -> Res<Vec<String>> {
    let mut changed: Vec<Changed> = vec![];
    let mut names = vec![];
    for prof in [Profile::Main, Profile::Sandbox, Profile::Coop] {
        let f = p.settings_ini(prof);
        let Ok(text) = crate::ini::read_text(&f) else { continue };
        let mut set = std::collections::HashMap::new();
        for key in VODKA_EXPERIMENTAL {
            let before = last_value(&text, key);
            // Off already, or never written and so at its default (off; rain_fix follows the
            // launcher, which Ocaso never turns on): nothing to do.
            if before.as_deref().is_none_or(|v| v.eq_ignore_ascii_case(SAFE_VALUE) || v.eq_ignore_ascii_case("default")) {
                continue;
            }
            set.insert(key.to_string(), SAFE_VALUE.to_string());
            changed.push(Changed { file: f.to_string_lossy().into_owned(), key: key.into(), before });
            if !names.contains(&key.to_string()) {
                names.push(key.to_string());
            }
        }
        if !set.is_empty() {
            // The list first: if Ocaso stops between the two writes, the next start still restores.
            fs::create_dir_all(aside_dir(p)).map_err(err("apartar los ajustes experimentales"))?;
            fs::write(vodka_list(p), serde_json::to_vec_pretty(&changed).unwrap()).map_err(err("apartar los ajustes experimentales"))?;
            let new = crate::ini::set_values(&text, &set, false);
            crate::util::write_atomic(&f, new.as_bytes())?;
        }
    }
    Ok(names)
}

/// Puts back what safe mode changed in settings.ini. A key the player changed during the game
/// (in F10) keeps the player's new value.
pub fn restore_vodka_settings(p: &Paths) -> Res<()> {
    let Ok(text) = fs::read_to_string(vodka_list(p)) else { return Ok(()) };
    let list: Vec<Changed> = serde_json::from_str(&text).unwrap_or_default();
    let mut failed = false;
    let mut by_file: Vec<(String, Vec<&Changed>)> = vec![];
    for c in &list {
        match by_file.iter_mut().find(|(f, _)| *f == c.file) {
            Some((_, v)) => v.push(c),
            None => by_file.push((c.file.clone(), vec![c])),
        }
    }
    for (file, items) in by_file {
        let path = PathBuf::from(&file);
        // Only files of this install: the list is never trusted to point elsewhere.
        if !path.starts_with(&p.root) {
            continue;
        }
        let Ok(text) = crate::ini::read_text(&path) else { continue };
        let mut set = std::collections::HashMap::new();
        for c in items {
            if last_value(&text, &c.key).is_some_and(|v| v.eq_ignore_ascii_case(SAFE_VALUE)) {
                if let Some(b) = &c.before {
                    set.insert(c.key.clone(), b.clone());
                }
            }
        }
        if set.is_empty() {
            continue;
        }
        let new = crate::ini::set_values(&text, &set, false);
        if crate::util::write_atomic(&path, new.as_bytes()).is_err() {
            failed = true;
        }
    }
    if failed {
        return Err("algunos ajustes de VODKA no se pudieron devolver tras el modo seguro: cierra el juego y vuelve a abrir Ocaso".into());
    }
    let _ = fs::remove_file(vodka_list(p));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rep(errors: &[&str], exit: &str) -> LogReport {
        LogReport { found: true, errors: errors.iter().map(|s| s.to_string()).collect(), exit_line: exit.into(), ..Default::default() }
    }

    fn ended<'a>(code: Option<i32>, seconds: i64, r: &'a LogReport, mods: &'a [String]) -> Ended<'a> {
        Ended { code, seconds, report: r, mods, safe: false, closed_by_ocaso: false, vodka: false, gpu_temp_max: None, mod_fault: None }
    }

    #[test]
    fn a_normal_exit_is_not_a_crash() {
        let r = rep(&[], "INFO larp_hle::modules::lifecycle: title: ending (suspended)");
        assert_eq!(explain(&ended(Some(0), 600, &r, &[])), None);
        assert_eq!(explain(&ended(Some(1), 600, &r, &[])), None);
        let r = rep(&[], "");
        assert_eq!(explain(&ended(Some(0), 30, &r, &[])), None);
        let mut e = ended(Some(-1), 30, &r, &[]);
        e.closed_by_ocaso = true;
        assert_eq!(explain(&e), None);
    }

    #[test]
    fn mods_first_try_safe_mode() {
        let r = rep(&[], "");
        let mods = vec!["Kerosene".to_string()];
        let c = explain(&ended(Some(0xC000_0005u32 as i32), 20, &r, &mods)).unwrap();
        assert_eq!(c.title, "El juego se cerró al abrirse");
        assert_eq!(c.fixes, ["safe", "diagnose", "help"]);
        assert_eq!(c.mods, mods);
        let mut e = ended(Some(0xC000_0005u32 as i32), 20, &r, &mods);
        e.safe = true;
        let c = explain(&e).unwrap();
        assert!(!c.fixes.contains(&"safe".to_string()));
        assert!(c.cause.contains("no es cosa de un mod"));
    }

    #[test]
    fn reads_the_log() {
        let r = rep(&["2026-12-11T10:00:00Z ERROR larp_gpu: present failed: DXGI_ERROR_DEVICE_REMOVED"], "");
        let c = explain(&ended(Some(-1), 900, &r, &[])).unwrap();
        assert_eq!(c.title, "El juego se cerró solo a los 15 min");
        assert_eq!(c.fixes[0], "graphics");
        assert_eq!(c.evidence, ["ERROR larp_gpu: present failed: DXGI_ERROR_DEVICE_REMOVED"]);
        let r = rep(&["thread 'main' panicked at src/x.rs:1: boom"], "");
        let c = explain(&ended(Some(101), 300, &r, &[])).unwrap();
        assert_eq!(c.fixes, ["ports", "help"]);
        let r = rep(&[], "");
        let c = explain(&ended(Some(0xC000_0135u32 as i32), 3, &r, &[])).unwrap();
        assert!(c.cause.contains("pieza"));
    }

    /// The game that froze two minutes in on 19-12-2026: VISE's log has the fault, and the next line
    /// is Leonida Rebalance's (its tag is «Keys»); the line before is a timing note about Modmee.
    #[test]
    fn names_the_mod_vise_blames() {
        let log = "[INFO] [Keys] Leonida Rebalance 0.3.0 geladen\n[WARN] perf hitch: severe 17104us top Modmee Character Editor 16189us\n[ERROR] live native trampoline faulted (handler=0x00007FFDFC0524C0): EXCEPTION_ACCESS_VIOLATION (0xC0000005) reading 0x0000000000000008 at larp-image-b99f876b74d4a77f.dll+0x4AAD563 (ip=0x00007FFDFC07D563)\n[INFO] [Keys] VISE-Overlay fehlt. In vise.ini unter [vise] enable_overlay = true prüfen.\n";
        let mods: Vec<String> = ["Companion Pets", "Leonida Rebalance · Keys", "Modmee Character Editor", "No Filter", "VISE"].iter().map(|s| s.to_string()).collect();
        let f = read_vise(log, &mods).unwrap();
        assert_eq!(f.name.as_deref(), Some("Leonida Rebalance · Keys"));
        assert_eq!(f.lines.len(), 2);
        let r = rep(&[], "");
        let mut e = ended(Some(0xCFFF_FFFFu32 as i32), 130, &r, &mods);
        e.vodka = true;
        e.mod_fault = Some(&f);
        let c = explain(&e).unwrap();
        assert!(c.cause.starts_with("Falló el mod Leonida Rebalance · Keys:"), "{}", c.cause);
        assert_eq!(c.fixes, ["mods", "safe", "help"]);
        assert!(c.evidence[0].contains("trampoline faulted"));
        // a script that names itself
        let f = read_vise("[ERROR] luau runtime error in scripts\\nofilter.luau:12: attempt to index nil\n", &mods).unwrap();
        assert_eq!(f.name.as_deref(), Some("No Filter"));
        // nothing nameable: still a mod fault, safe mode first
        let f = read_vise("[ERROR] native call faulted: EXCEPTION_ACCESS_VIOLATION\n", &mods).unwrap();
        assert_eq!(f.name, None);
        e.mod_fault = Some(&f);
        assert_eq!(explain(&e).unwrap().fixes, ["safe", "mods", "help"]);
        // no errors, or a game in safe mode: nothing from VISE
        assert_eq!(read_vise("[INFO] loaded plugin 'x.asi'\n[ERROR] game folder not found\n", &mods), None);
        e.safe = true;
        assert!(!explain(&e).unwrap().cause.contains("Falló el mod"));
    }

    #[test]
    fn vodka_reads_its_own_messages() {
        let r = rep(&[], "");
        let mut r = r;
        r.last_lines = vec!["larp: Windows commit limit reached while committing 65536 bytes of physical pages: (os error 1455).".into()];
        let mods = vec!["Kerosene".to_string()];
        let mut e = ended(Some(0xC000_0409u32 as i32), 400, &r, &mods);
        e.vodka = true;
        let c = explain(&e).unwrap();
        assert!(c.cause.contains("memoria virtual"), "{}", c.cause);
        assert_eq!(c.fixes, ["safe", "heavy", "vodka", "diagnose", "help"]);
        assert_eq!(c.evidence.len(), 1);
        // Nothing VODKA names: the general reading.
        let r = rep(&[], "");
        let mut e = ended(Some(0xC000_0409u32 as i32), 400, &r, &[]);
        e.vodka = true;
        assert_eq!(explain(&e).unwrap().fixes, ["diagnose", "help"]);
    }

    #[test]
    fn vodka_safe_mode_is_undone_and_keeps_the_players_changes() {
        let tmp = std::env::temp_dir().join(format!("ocaso-safe-vodka-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let root = tmp.join("VODKA");
        fs::create_dir_all(root.join("shader-replace")).unwrap();
        fs::write(root.join("vodka.exe"), b"").unwrap();
        let p = Paths::new(&root.to_string_lossy()).unwrap();
        assert!(p.vodka);
        let main = p.settings_ini(Profile::Main);
        let sand = p.settings_ini(Profile::Sandbox);
        fs::create_dir_all(main.parent().unwrap()).unwrap();
        fs::create_dir_all(sand.parent().unwrap()).unwrap();
        let text = "[Picture]\r\n; Reflex 2 Frame Warp. Values: default, off, on.\r\nframe_warp = on\r\nframe_warp_reach = 2.5\r\nneural_rendering = on\r\nrain_fix = default\r\n";
        fs::write(&main, text).unwrap();
        fs::write(&sand, "neural_rendering = on\nframe_warp = off\n").unwrap();
        // The store is empty: set_aside still turns VODKA's experiments off.
        assert!(set_aside(&p).unwrap().is_empty());
        let during = fs::read_to_string(&main).unwrap();
        assert!(during.contains("frame_warp = off\r\n") && during.contains("neural_rendering = off\r\n"));
        assert!(during.contains("frame_warp_reach = 2.5") && during.contains("rain_fix = default"), "nothing else changes");
        assert!(fs::read_to_string(&sand).unwrap().contains("neural_rendering = off"));
        // In the game the player turns neural rendering back on in the sandbox: that stays.
        fs::write(&sand, "neural_rendering = on\nframe_warp = off\n").unwrap();
        restore(&p).unwrap();
        assert_eq!(fs::read_to_string(&main).unwrap(), text, "byte for byte what it was");
        assert_eq!(fs::read_to_string(&sand).unwrap(), "neural_rendering = on\nframe_warp = off\n");
        assert!(!vodka_list(&p).exists());
        // A second restore (Ocaso starting again) does nothing.
        restore(&p).unwrap();
        assert_eq!(fs::read_to_string(&main).unwrap(), text);
        // LarpCity's settings are never touched by this.
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn safe_mode_verdict() {
        let c = Crash { mods: vec!["A".into(), "B".into()], ..Default::default() };
        assert!(verdict(true, Some(&c)).unwrap().contains("A, B"));
        assert_eq!(verdict(false, Some(&c)), None);
        assert_eq!(verdict(true, None), None);
    }

    #[test]
    fn safe_mode_sets_aside_and_restores() {
        let tmp = std::env::temp_dir().join(format!("ocaso-safe-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let root = tmp.join("Larp");
        fs::create_dir_all(root.join("bin").join("plugins")).unwrap();
        fs::write(root.join("bin").join("larp.exe"), b"x").unwrap();
        fs::write(root.join("bin").join("version.dll"), b"loader").unwrap();
        fs::write(root.join("bin").join("plugins").join("a.asi"), b"a").unwrap();
        fs::write(root.join("bin").join("mine.ini"), b"keep").unwrap();
        let p = Paths { root: root.clone(), vodka: false };
        let store = p.enhanced().join("tienda");
        fs::create_dir_all(&store).unwrap();
        let inst = crate::tienda::Installed { id: "kero".into(), name: "Kerosene".into(), placed: vec!["version.dll".into(), "plugins/a.asi".into()], ..Default::default() };
        fs::write(store.join("kero.json"), serde_json::to_string(&inst).unwrap()).unwrap();
        assert_eq!(set_aside(&p).unwrap(), ["Kerosene"]);
        assert!(!root.join("bin").join("version.dll").exists());
        assert!(!root.join("bin").join("plugins").join("a.asi").exists());
        assert!(root.join("bin").join("mine.ini").exists(), "the player's own files stay");
        restore(&p).unwrap();
        assert_eq!(fs::read(root.join("bin").join("version.dll")).unwrap(), b"loader");
        assert!(root.join("bin").join("plugins").join("a.asi").exists());
        assert!(!aside_list(&p).exists());
        let _ = fs::remove_dir_all(&tmp);
    }
}
