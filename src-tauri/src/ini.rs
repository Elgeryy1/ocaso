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
    for (k, v) in &changes {
        let o = opts.iter().find(|o| &o.key == k).ok_or(format!("{k} no es una opción de esta versión de LarpCity"))?;
        let ok = v == "default"
            || o.values.iter().any(|x| x == v)
            || o.range.map(|(a, b)| v.parse::<f64>().map(|x| x >= a && x <= b).unwrap_or(false)).unwrap_or(false)
            || (o.values.is_empty() && o.range.is_none());
        if !ok {
            return Err(format!("{v} no es un valor válido de {k}"));
        }
    }
    if paths.vodka {
        // VODKA 0.7.5's own table and the combinations it refuses (vodka_settings.rs).
        crate::vodka_settings::check_ini_changes(&opts, &changes, &crate::hw_profiles::card())?;
    }
    let changed: HashMap<String, String> = changes
        .into_iter()
        .filter(|(k, v)| opts.iter().any(|o| &o.key == k && &o.value != v))
        .collect();
    if changed.is_empty() {
        return Ok(0);
    }
    backup_file(paths, &p, profile.key())?;
    let new_text = set_values(&text, &changed, false);
    write_atomic(&p, new_text.as_bytes())?;
    Ok(changed.len())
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
    if !["30", "40", "60"].contains(&frame_rate) {
        return Err("frame_rate es 30, 40 o 60".into());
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
