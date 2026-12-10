//! Performance figures read from LarpCity's own log (logs\play.log and, while the game runs,
//! logs\play.log.err). Every number shown by the launcher comes from a line LarpCity wrote.

use crate::util::{decode_text, Paths};
use regex::Regex;
use serde::Serialize;
use std::fs;
use std::sync::OnceLock;

#[derive(Clone, Serialize, Default)]
pub struct Sample {
    pub t: String,
    pub fps: f64,
    pub ms: f64,
    pub gpu_ms: f64,
    /// "the card about N% busy": how busy LarpCity measured the graphics card.
    pub gpu_busy: Option<f64>,
    pub draws: u32,
    pub vram_used: Option<u32>,
    pub vram_budget: Option<u32>,
    pub shared_used: Option<u32>,
}

#[derive(Clone, Serialize, Default)]
pub struct Pacing {
    pub frames: u32,
    pub median: f64,
    pub p95: f64,
    pub p99: f64,
    pub longest: f64,
}

#[derive(Clone, Serialize, Default)]
pub struct Capability {
    pub name: String,
    pub available: bool,
    pub detail: String,
}

#[derive(Clone, Serialize, Default)]
pub struct LogReport {
    pub found: bool,
    pub build: String,
    pub console: String,
    pub gpu: String,
    pub shader_heap_mib: Option<u32>,
    pub settings_line: String,
    pub capabilities: Vec<Capability>,
    pub samples: Vec<Sample>,
    pub pacing: Vec<Pacing>,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
    pub last_lines: Vec<String>,
    pub exit_line: String,
    pub summary: Summary,
    pub modified: Option<String>,
}

#[derive(Clone, Serialize, Default)]
pub struct Summary {
    pub samples: usize,
    pub avg_fps: f64,
    pub median_fps: f64,
    pub low_fps: f64,
    pub max_fps: f64,
    pub avg_gpu_ms: f64,
    pub avg_gpu_busy: Option<f64>,
    pub peak_vram: Option<u32>,
    pub vram_budget: Option<u32>,
}

fn re(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).unwrap())
}

fn strip_ansi(s: &str) -> String {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"\x1b\[[0-9;]*m").replace_all(s, "").into_owned()
}

/// The pipelines LarpCity says it kept from earlier runs: the last
/// "those of the title's creations in earlier runs are queued listed=N" line of the log.
pub fn pipelines_listed(text: &str) -> Option<u64> {
    static L: OnceLock<Regex> = OnceLock::new();
    let r = re(&L, r"earlier runs are queued\s+listed=(\d+)");
    text.lines().rev().find_map(|raw| r.captures(&strip_ansi(raw)).and_then(|c| c[1].parse().ok()))
}

pub fn read_log_text(paths: &Paths) -> Option<(String, Option<String>)> {
    let log = paths.logs().join("play.log");
    let mut text = String::new();
    let mut modified = None;
    if let Ok(b) = fs::read(&log) {
        text.push_str(&decode_text(&b));
        modified = fs::metadata(&log).and_then(|m| m.modified()).ok().map(|t| {
            let dt: chrono::DateTime<chrono::Local> = t.into();
            dt.format("%Y-%m-%d %H:%M").to_string()
        });
    }
    if let Ok(b) = fs::read(log.with_extension("log.err")) {
        text.push('\n');
        text.push_str(&decode_text(&b));
    }
    if text.trim().is_empty() { None } else { Some((text, modified)) }
}

pub fn parse(text: &str) -> LogReport {
    static FPS: OnceLock<Regex> = OnceLock::new();
    static MEM: OnceLock<Regex> = OnceLock::new();
    static PACE: OnceLock<Regex> = OnceLock::new();
    static CAP: OnceLock<Regex> = OnceLock::new();
    static HEAP: OnceLock<Regex> = OnceLock::new();
    static BUSY: OnceLock<Regex> = OnceLock::new();
    let busy_re = re(&BUSY, r"the card about (\d+)% busy");
    let fps_re = re(&FPS, r"^(\S+)\s+INFO larp_gpu::host: ([\d.]+) fps, ([\d.]+) ms/frame \(.*?; ([\d.]+) ms on the GPU.*?\), (\d+) draws/frame");
    let mem_re = re(&MEM, r"card's own in use (\d+) MB of a budget of (\d+) MB, the PC's shared with the card in use (\d+) MB");
    let pace_re = re(&PACE, r"times between presents over (\d+) frames: shortest [\d.]+ ms, median ([\d.]+), 95th percentile ([\d.]+), 99th ([\d.]+), longest ([\d.]+)");
    let cap_re = re(&CAP, r"^dlss\s+(frame generation by )?(\S+?) (available|not there)(.*)$");
    let heap_re = re(&HEAP, r"^nvidia\s+shader heap: (\d+) MiB");

    let mut r = LogReport { found: true, ..Default::default() };
    for raw in text.lines() {
        let line = strip_ansi(raw);
        let l = line.trim_end();
        if let Some(rest) = l.strip_prefix("build ") {
            r.build = rest.trim().to_string();
        } else if let Some(rest) = l.strip_prefix("console ") {
            r.console = rest.trim().to_string();
        } else if let Some(rest) = l.strip_prefix("gpu ") {
            r.gpu = rest.trim().to_string();
        } else if l.starts_with("settings ") && l.contains("options set") {
            r.settings_line = l["settings".len()..].trim().to_string();
        } else if let Some(c) = heap_re.captures(l) {
            r.shader_heap_mib = c[1].parse().ok();
        } else if let Some(c) = cap_re.captures(l) {
            let base = c[2].trim_end_matches(':');
            let name = if c.get(1).is_some() { format!("fg-{}", base.to_ascii_lowercase()) } else { base.to_ascii_lowercase() };
            if !r.capabilities.iter().any(|x| x.name == name) {
                r.capabilities.push(Capability {
                    name,
                    available: &c[3] == "available",
                    detail: c[4].trim_start_matches(':').trim().to_string(),
                });
            }
        }
        if let Some(c) = fps_re.captures(l) {
            r.samples.push(Sample {
                t: c[1].to_string(),
                fps: c[2].parse().unwrap_or(0.0),
                ms: c[3].parse().unwrap_or(0.0),
                gpu_ms: c[4].parse().unwrap_or(0.0),
                draws: c[5].parse().unwrap_or(0),
                gpu_busy: busy_re.captures(l).and_then(|b| b[1].parse().ok()),
                ..Default::default()
            });
        } else if let Some(c) = mem_re.captures(l) {
            if let Some(s) = r.samples.last_mut() {
                s.vram_used = c[1].parse().ok();
                s.vram_budget = c[2].parse().ok();
                s.shared_used = c[3].parse().ok();
            }
        } else if let Some(c) = pace_re.captures(l) {
            r.pacing.push(Pacing {
                frames: c[1].parse().unwrap_or(0),
                median: c[2].parse().unwrap_or(0.0),
                p95: c[3].parse().unwrap_or(0.0),
                p99: c[4].parse().unwrap_or(0.0),
                longest: c[5].parse().unwrap_or(0.0),
            });
        }
        if l.contains(" WARN ") {
            r.warnings.push(compact(l));
        } else if l.contains(" ERROR ") || l.contains("panicked") {
            r.errors.push(compact(l));
        }
        if l.starts_with("exit ") || l.contains("title: ending") {
            r.exit_line = compact(l);
        }
    }
    let n = r.warnings.len();
    if n > 60 {
        r.warnings.drain(0..n - 60);
    }
    r.last_lines = text.lines().rev().filter(|l| !l.trim().is_empty()).take(25).map(|l| compact(&strip_ansi(l))).collect();
    r.last_lines.reverse();
    r.summary = summarize(&r.samples);
    r
}

fn compact(l: &str) -> String {
    let s = l.trim();
    if s.chars().count() > 400 { s.chars().take(400).collect::<String>() + "…" } else { s.to_string() }
}

/// Loading screens show as near-zero frame rates; the summary leaves out samples under 5 fps.
pub fn summarize(samples: &[Sample]) -> Summary {
    let play: Vec<&Sample> = samples.iter().filter(|s| s.fps >= 5.0).collect();
    let mut s = Summary { samples: play.len(), ..Default::default() };
    if play.is_empty() {
        return s;
    }
    let mut fps: Vec<f64> = play.iter().map(|x| x.fps).collect();
    fps.sort_by(|a, b| a.partial_cmp(b).unwrap());
    s.avg_fps = fps.iter().sum::<f64>() / fps.len() as f64;
    s.median_fps = fps[fps.len() / 2];
    s.low_fps = fps[(fps.len() as f64 * 0.05).floor() as usize];
    s.max_fps = *fps.last().unwrap();
    s.avg_gpu_ms = play.iter().map(|x| x.gpu_ms).sum::<f64>() / play.len() as f64;
    let busy: Vec<f64> = play.iter().filter_map(|x| x.gpu_busy).collect();
    s.avg_gpu_busy = if busy.is_empty() { None } else { Some(busy.iter().sum::<f64>() / busy.len() as f64) };
    s.peak_vram = samples.iter().filter_map(|x| x.vram_used).max();
    s.vram_budget = samples.iter().filter_map(|x| x.vram_budget).last();
    s
}

pub fn report(paths: &Paths) -> LogReport {
    match read_log_text(paths) {
        Some((t, m)) => {
            let mut r = parse(&t);
            r.modified = m;
            r
        }
        None => LogReport::default(),
    }
}

#[cfg(test)]
mod pipeline_tests {
    #[test]
    fn reads_listed_pipelines() {
        let log = "\x1b[2m2026-12-09T18:39:35Z\x1b[0m INFO larp_gpu::pipeline::make: pipelines: those of the title's creations in earlier runs are queued \x1b[3mlisted\x1b[0m\x1b[2m=\x1b[0m83538 \x1b[3mqueued\x1b[0m=83538\n";
        assert_eq!(super::pipelines_listed(log), Some(83538));
        assert_eq!(super::pipelines_listed("nothing"), None);
    }
}
