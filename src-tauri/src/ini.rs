//! Reads and edits LarpCity's ini files without touching anything but the values we change.
//!
//! settings.ini documents each option in the comment lines above it, ending in
//! `; Values: a, b, c. Takes effect ...`. We read those lists and refuse any value not in them,
//! so the launcher can only offer what this LarpCity build really supports. With VODKA, the
//! values are also checked against VODKA 0.7.5's table and its combination rules (vodka_settings.rs).

use crate::util::{backup_file, decode_text, err, write_atomic, Paths, Res};
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Clone, Debug, Serialize)]
pub struct IniOption {
    pub section: String,
    pub key: String,
    pub value: String,
    pub title: String,
    pub about: String,
    /// Explicit list of accepted values; empty when the doc gives a range (`0 to 30`) or a path.
    pub values: Vec<String>,
    pub range: Option<(f64, f64)>,
    pub takes_effect: String,
    pub env: Option<String>,
}

fn newline_of(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

/// Parses settings.ini into options with their documented values.
pub fn parse_settings(text: &str) -> Vec<IniOption> {
    let mut out = vec![];
    let mut section = String::new();
    let mut comments: Vec<String> = vec![];
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].to_string();
            comments.clear();
            continue;
        }
        if let Some(c) = line.strip_prefix(';') {
            comments.push(c.trim().to_string());
            continue;
        }
        if line.is_empty() {
            comments.clear();
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim().to_string();
            let value = v.trim().to_string();
            let mut title = String::new();
            let mut about = String::new();
            let mut values = vec![];
            let mut range = None;
            let mut takes_effect = String::new();
            let mut env = None;
            for c in &comments {
                if let Some(rest) = c.strip_prefix("Values:") {
                    let rest = rest.trim();
                    // "default, a, b. Takes effect at once. LARP_X wins over it."
                    let (list, tail) = match rest.find(". ") {
                        Some(i) => (&rest[..i], &rest[i + 2..]),
                        None => (rest.trim_end_matches('.'), ""),
                    };
                    let items: Vec<String> = list.split(", ").map(|s| s.trim().to_string()).collect();
                    for it in &items {
                        if let Some((a, b)) = it.split_once(" to ") {
                            if let (Ok(a), Ok(b)) = (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
                                range = Some((a, b));
                                continue;
                            }
                        }
                        if it.starts_with("a folder") {
                            continue;
                        }
                        let it = it.trim_end_matches(" (off)").to_string();
                        if !values.contains(&it) {
                            values.push(it);
                        }
                    }
                    takes_effect = tail
                        .split(". ")
                        .find(|s| s.starts_with("Takes effect"))
                        .unwrap_or("")
                        .trim_end_matches('.')
                        .to_string();
                    env = tail.split_whitespace().find(|w| w.starts_with("LARP_")).map(|s| s.to_string());
                } else if title.is_empty() {
                    match c.split_once(". ") {
                        Some((t, a)) => {
                            title = t.to_string();
                            about = a.to_string();
                        }
                        None => title = c.clone(),
                    }
                } else {
                    if !about.is_empty() {
                        about.push(' ');
                    }
                    about.push_str(c);
                }
            }
            out.push(IniOption { section: section.clone(), key, value, title, about, values, range, takes_effect, env });
        }
        comments.clear();
    }
    out
}

/// Replaces the value of `key = value` lines (in any section) and keeps every other byte.
/// Keys not found are appended at the end when `append_missing` is set.
pub fn set_values(text: &str, changes: &HashMap<String, String>, append_missing: bool) -> String {
    let nl = newline_of(text);
    let mut seen: Vec<&str> = vec![];
    let mut lines: Vec<String> = vec![];
    for raw in text.split('\n') {
        let had_cr = raw.ends_with('\r');
        let line = raw.trim_end_matches('\r');
        let t = line.trim_start();
        let mut replaced = None;
        if !t.starts_with(';') && !t.starts_with('#') && !t.starts_with('[') {
            if let Some((k, _)) = line.split_once('=') {
                let key = k.trim();
                if let Some((ck, v)) = changes.get_key_value(key) {
                    let indent = &line[..line.len() - line.trim_start().len()];
                    replaced = Some(format!("{indent}{key} = {v}"));
                    seen.push(ck.as_str());
                }
            }
        }
        let mut l = replaced.unwrap_or_else(|| line.to_string());
        if had_cr {
            l.push('\r');
        }
        lines.push(l);
    }
    let mut out = lines.join("\n");
    if append_missing {
        let mut missing: Vec<(&String, &String)> = changes.iter().filter(|(k, _)| !seen.contains(&k.as_str())).collect();
        missing.sort();
        for (k, v) in missing {
            if !out.ends_with('\n') && !out.is_empty() {
                out.push_str(nl);
            }
            out.push_str(&format!("{k} = {v}{nl}"));
        }
    }
    out
}

/// `key = value` pairs of a simple ini (controls.ini, options.ini); `;` and `#` start comments.
pub fn simple_map(text: &str) -> Vec<(String, String)> {
    let mut out = vec![];
    for raw in text.lines() {
        let t = raw.trim();
        if t.is_empty() || t.starts_with(';') || t.starts_with('#') || t.starts_with('[') {
            continue;
        }
        let t = t.split(';').next().unwrap_or("").trim();
        if let Some((k, v)) = t.split_once('=') {
            out.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    out
}

pub fn read_text(p: &Path) -> Res<String> {
    let raw = fs::read(p).map_err(err(&format!("leer {}", p.display())))?;
    Ok(decode_text(&raw))
}

// ---------- settings.ini ----------

pub fn read_settings(paths: &Paths, profile: crate::util::Profile) -> Res<Vec<IniOption>> {
    let p = paths.settings_ini(profile);
    if !p.is_file() {
        return Err(format!(
            "aún no existe {}: LarpCity lo crea la primera vez que arranca el juego con este perfil",
            p.display()
        ));
    }
    Ok(parse_settings(&read_text(&p)?))
}

pub fn write_settings(
    paths: &Paths,
    profile: crate::util::Profile,
    changes: HashMap<String, String>,
) -> Res<usize> {
    crate::util::ensure_not_running("cambiar los ajustes desde el launcher (usa F10 dentro del juego)")?;
    let p = paths.settings_ini(profile);
    let text = read_text(&p)?;
    let opts = parse_settings(&text);
    // VODKA: an option of its own table that this settings.ini does not have yet (written by an
    // older VODKA, e.g. frame_warp before 0.7.5) is still accepted; it is checked against that
    // table (check_ini_changes) and added where VODKA adds it (`added_in_section`).
    let missing_ok = |k: &str| paths.vodka && crate::vodka_settings::def(k).is_some_and(|d| d.store == crate::vodka_settings::Store::Ini);
    for (k, v) in &changes {
        let Some(o) = opts.iter().find(|o| &o.key == k) else {
            if missing_ok(k) {
                continue;
            }
            return Err(if paths.vodka { format!("{k} no es una opción de VODKA") } else { format!("{k} no es una opción de esta versión de LarpCity") });
        };
        // VODKA: a value of its table this file's comment does not list yet (written by an older
        // VODKA) is checked by check_ini_changes, with the release that brought it.
        let ok = v == "default"
            || o.values.iter().any(|x| x == v)
            || (paths.vodka && crate::vodka_settings::def(k).is_some_and(|d| crate::vodka_settings::accepts(d, v)))
            || o.range.map(|(a, b)| v.parse::<f64>().map(|x| x >= a && x <= b).unwrap_or(false)).unwrap_or(false)
            || (o.values.is_empty() && o.range.is_none());
        if !ok {
            return Err(format!("{v} no es un valor válido de {k}"));
        }
    }
    if paths.vodka {
        // VODKA's own table (by the installed release) and the combinations it refuses (vodka_settings.rs).
        let installed = crate::vodka_update::installed_version(&paths.root).unwrap_or_default();
        crate::vodka_settings::check_ini_changes(&opts, &changes, &crate::hw_profiles::card(), &installed)?;
    }
    let (present, added): (HashMap<String, String>, HashMap<String, String>) = changes
        .into_iter()
        .filter(|(k, v)| match opts.iter().find(|o| &o.key == k) {
            Some(o) => &o.value != v,
            None => v != "default", // "default" for a missing key is what the game does already
        })
        .partition(|(k, _)| opts.iter().any(|o| &o.key == k));
    if present.is_empty() && added.is_empty() {
        return Ok(0);
    }
    let n = present.len() + added.len();
    backup_file(paths, &p, profile.key())?;
    let new_text = added_in_section(&set_values(&text, &present, false), "picture", &added);
    write_atomic(&p, new_text.as_bytes())?;
    Ok(n)
}

/// `key = value` lines added after the last entry of `[section]` (after its header when it has
/// none; at the end, under a new header, when the file has no such section), as VODKA's own
/// settings file does (larp-hle settings/file.rs, `set`). Keeps the file's line ending.
pub fn added_in_section(text: &str, section: &str, added: &HashMap<String, String>) -> String {
    if added.is_empty() {
        return text.to_string();
    }
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut new: Vec<(&String, &String)> = added.iter().collect();
    new.sort();
    let new: Vec<String> = new.into_iter().map(|(k, v)| format!("{k} = {v}")).collect();
    let is_header = |l: &str| l.trim().starts_with('[') && l.trim().ends_with(']');
    let is_entry = |l: &str| {
        let t = l.trim();
        !t.is_empty() && !t.starts_with([';', '#', '[']) && t.contains('=')
    };
    match lines.iter().position(|l| l.trim().eq_ignore_ascii_case(&format!("[{section}]"))) {
        Some(h) => {
            let end = lines[h + 1..].iter().position(|l| is_header(l)).map_or(lines.len(), |n| h + 1 + n);
            let at = (h + 1..end).rev().find(|&i| is_entry(&lines[i])).map_or(h + 1, |i| i + 1);
            for (j, l) in new.into_iter().enumerate() {
                lines.insert(at + j, l);
            }
        }
        None => {
            lines.push(format!("[{section}]"));
            lines.extend(new);
        }
    }
    let mut out = lines.join(nl);
    if text.ends_with('\n') || text.is_empty() {
        out.push_str(nl);
    }
    out
}

// ---------- options.ini ----------

#[derive(Serialize)]
pub struct LaunchOptions {
    pub frame_rate: String,
    pub stream_budget: String,
}

pub fn read_options(paths: &Paths) -> LaunchOptions {
    let mut o = LaunchOptions { frame_rate: "60".into(), stream_budget: "default".into() };
    if let Ok(t) = read_text(&paths.options_ini()) {
        for (k, v) in simple_map(&t) {
            match k.to_ascii_lowercase().as_str() {
                "frame_rate" => o.frame_rate = v.to_ascii_lowercase(),
                "stream_budget" => o.stream_budget = v.to_ascii_lowercase(),
                _ => {}
            }
        }
    }
    o
}

pub fn write_options(paths: &Paths, frame_rate: &str, stream_budget: &str) -> Res<()> {
    let rates = crate::vodka_settings::frame_rates(paths);
    if !rates.contains(&frame_rate) {
        return Err(format!("frame_rate es {}", rates.join(", ")));
    }
    let sb_ok = stream_budget == "default"
        || (stream_budget.len() <= 7 && stream_budget.parse::<u32>().map(|n| n > 0).unwrap_or(false));
    if !sb_ok {
        return Err("stream_budget es default o un número de MB, como 2000".into());
    }
    let p = paths.options_ini();
    let text = read_text(&p).unwrap_or_default();
    let mut ch = HashMap::new();
    ch.insert("frame_rate".to_string(), frame_rate.to_string());
    ch.insert("stream_budget".to_string(), stream_budget.to_string());
    backup_file(paths, &p, "root")?;
    write_atomic(&p, set_values(&text, &ch, true).as_bytes())
}

// ---------- controls.ini ----------

pub fn read_controls(paths: &Paths) -> Res<Vec<(String, String)>> {
    let p = paths.controls_ini();
    if !p.is_file() {
        let ex = paths.root.join("controls.example.ini");
        return Ok(simple_map(&read_text(&ex)?));
    }
    Ok(simple_map(&read_text(&p)?))
}

pub fn write_controls(paths: &Paths, changes: HashMap<String, String>) -> Res<()> {
    let p = paths.controls_ini();
    let text = if p.is_file() {
        read_text(&p)?
    } else {
        "# Mouse & Keyboard controls for larp (editable live via F10 -> Controls)\n".to_string()
    };
    for (k, v) in &changes {
        if !k.chars().all(|c| c.is_ascii_lowercase() || c == '_' || c.is_ascii_digit()) {
            return Err(format!("nombre de acción no válido: {k}"));
        }
        if v.contains(['\n', '\r', ';', '#', '=']) {
            return Err(format!("valor no válido para {k}"));
        }
    }
    backup_file(paths, &p, "root")?;
    // The menu's custom profile keeps bindings; classic/modern would replace them.
    let mut changes = changes;
    if !changes.contains_key("profile") {
        changes.insert("profile".into(), "custom".into());
    }
    write_atomic(&p, set_values(&text, &changes, true).as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vodka_options_missing_from_an_older_file_are_added_in_their_section() {
        crate::util::TEST_IGNORE_RUNNING_GAME.store(true, std::sync::atomic::Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!("ocaso-ini-vodka-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("shader-replace")).unwrap();
        fs::write(root.join("vodka.exe"), b"MZ").unwrap();
        let paths = Paths::new(&root.to_string_lossy()).unwrap();
        assert!(paths.vodka);
        let ini = paths.settings_ini(crate::util::Profile::Main);
        fs::create_dir_all(ini.parent().unwrap()).unwrap();
        // An older VODKA's file: no frame_warp in it.
        let old = "; head\r\n[picture]\r\n; Upscaler.\r\n; Values: default, off, dlss, fsr, xess. Takes effect at once.\r\nupscaler = dlss\r\n\r\n[untested]\r\n; Water.\r\n; Values: default, 0, 1, 2, 3. Takes effect at once.\r\nwater_quality = default\r\n";
        fs::write(&ini, old).unwrap();
        let ch = |k: &str, v: &str| HashMap::from([(k.to_string(), v.to_string())]);
        assert_eq!(write_settings(&paths, crate::util::Profile::Main, ch("frame_warp", "default")).unwrap(), 0, "default on a missing key changes nothing");
        assert!(write_settings(&paths, crate::util::Profile::Main, ch("frame_warp", "maybe")).is_err(), "VODKA's own values only");
        assert!(write_settings(&paths, crate::util::Profile::Main, ch("not_a_vodka_key", "on")).unwrap_err().contains("no es una opción de VODKA"));
        let mut both = ch("frame_warp_reach", "1.5");
        both.insert("upscaler".into(), "fsr".into());
        assert_eq!(write_settings(&paths, crate::util::Profile::Main, both).unwrap(), 2);
        let now = fs::read_to_string(&ini).unwrap();
        let (picture, untested) = now.split_once("[untested]").unwrap();
        assert!(picture.contains("upscaler = fsr\r\nframe_warp_reach = 1.5\r\n"), "{now}");
        assert!(!untested.contains("frame_warp"));
        assert!(now.starts_with("; head\r\n") && now.contains("water_quality = default"));
        assert!(!now.replace("\r\n", "").contains('\n'), "CRLF kept");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn added_lines_go_after_the_sections_last_entry() {
        let add = HashMap::from([("b".to_string(), "2".to_string())]);
        assert_eq!(added_in_section("[picture]\na = 1\n; note\n\n[x]\nc = 3\n", "picture", &add), "[picture]\na = 1\nb = 2\n; note\n\n[x]\nc = 3\n");
        assert_eq!(added_in_section("[picture]\n[x]\n", "picture", &add), "[picture]\nb = 2\n[x]\n");
        assert_eq!(added_in_section("a = 1\n", "picture", &add), "a = 1\n[picture]\nb = 2\n");
    }

    #[test]
    fn keeps_comments_and_crlf() {
        let t = "[picture]\r\n; Upscaler. What upscales.\r\n; Values: default, off, dlss. Takes effect at once. LARP_UPSCALER wins over it.\r\nupscaler = default\r\n";
        let o = parse_settings(t);
        assert_eq!(o[0].values, vec!["default", "off", "dlss"]);
        assert_eq!(o[0].env.as_deref(), Some("LARP_UPSCALER"));
        let mut ch = HashMap::new();
        ch.insert("upscaler".to_string(), "dlss".to_string());
        let n = set_values(t, &ch, false);
        assert_eq!(n, t.replace("upscaler = default", "upscaler = dlss"));
    }
}
