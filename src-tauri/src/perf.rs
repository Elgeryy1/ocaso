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
    /// VODKA 0.7.6+: the performance advisor's last configuration estimate.
    #[serde(default)]
    pub advisor: Option<Advice>,
    /// VODKA 0.7.6+: the alerts the advisor showed (the last 20).
    #[serde(default)]
    pub alerts: Vec<Alert>,
    /// VODKA's hitch warnings: frames that took 50 ms or more, and 100 ms or more (Ocaso asks
    /// vodka.exe to report from 50 ms, LARP_HITCH_MS; startup is never counted).
    #[serde(default)]
    pub hitches_50: u32,
    #[serde(default)]
    pub hitches_100: u32,
}

/// "performance advisor: configuration estimate" (VODKA 0.8.1 larp-gpu overlay/advisor.rs:543-548).
#[derive(Clone, Serialize, serde::Deserialize, Default, Debug, PartialEq)]
pub struct Advice {
    /// "fits", "tight", "over"... as VODKA writes it.
    pub config_fit: String,
    pub est_gb: Option<f64>,
    pub budget_gb: Option<f64>,
    pub observed_fit: String,
    pub used_gb: Option<f64>,
    pub features: Vec<String>,
}

/// "performance advisor: alert shown" (advisor.rs:1008-1023): kind is Vram, Memory, SharedMemory
/// or Shaders (advisor.rs:627-632).
#[derive(Clone, Serialize, serde::Deserialize, Default, Debug, PartialEq)]
pub struct Alert {
    pub kind: String,
    pub summary: String,
}

/// The value of `key=` in a tracing line: a bare word, a number, "quoted" or [bracketed].
fn field<'a>(l: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!(" {key}=");
    let at = l.find(&pat).map(|i| i + pat.len()).or_else(|| l.strip_prefix(&pat[1..]).map(|_| pat.len() - 1))?;
    let rest = &l[at..];
    let (open, close) = match rest.chars().next()? {
        '"' => ('"', '"'),
        '[' => ('[', ']'),
        _ => return rest.split_whitespace().next(),
    };
    let inner = &rest[open.len_utf8()..];
    inner.find(close).map(|end| &inner[..end])
}

fn advisor_line(l: &str) -> Option<Advice> {
    if !l.contains("performance advisor: configuration estimate") {
        return None;
    }
    let num = |k: &str| field(l, k).and_then(|v| v.parse::<f64>().ok());
    Some(Advice {
        config_fit: field(l, "config_fit").unwrap_or_default().to_string(),
        est_gb: num("est_gb"),
        budget_gb: num("budget_gb"),
        observed_fit: field(l, "observed_fit").unwrap_or_default().to_string(),
        used_gb: num("used_gb"),
        features: field(l, "features").map(|f| f.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()).unwrap_or_default(),
    })
}

fn alert_line(l: &str) -> Option<Alert> {
    if !l.contains("performance advisor: alert shown") {
        return None;
    }
    let kind = field(l, "kind")?;
    matches!(kind, "Vram" | "Memory" | "SharedMemory" | "Shaders").then(|| Alert { kind: kind.to_string(), summary: field(l, "summary").unwrap_or_default().chars().take(200).collect() })
}

/// "hitch: frame interval exceeded threshold dt_ms=N" (VODKA 0.8.1 larp-gpu host.rs:18308-18332).
fn hitch_ms(l: &str) -> Option<f64> {
    if !l.contains("hitch: frame interval exceeded threshold") {
        return None;
    }
    field(l, "dt_ms")?.parse().ok()
}

/// The frame times of the pacing lines, weighted by their frames: (median, 99th percentile) in ms.
pub fn pacing_figures(p: &[Pacing]) -> (Option<f64>, Option<f64>) {
    let frames: f64 = p.iter().map(|x| x.frames as f64).sum();
    if frames <= 0.0 {
        return (None, None);
    }
    let w = |f: &dyn Fn(&Pacing) -> f64| p.iter().map(|x| f(x) * x.frames as f64).sum::<f64>() / frames;
    (Some(w(&|x| x.median)), Some(w(&|x| x.p99)))
}

/// VODKA's own record of the card's memory over a game (`data\7952987A\vram-observed.json`,
/// written beside settings.ini by larp-gpu cardmem/observed.rs; fields of vram.rs:112-127).
#[derive(Clone, Serialize, serde::Deserialize, Default, Debug, PartialEq)]
pub struct VramObserved {
    pub gpu: String,
    pub driver_version: String,
    pub windows: u64,
    pub peak_used_mb: u64,
    pub median_used_mb: u64,
    pub median_budget_mb: u64,
    pub max_pressure_level: u64,
    pub over_target_samples: u64,
    pub total_samples: u64,
    /// The settings it was measured with, as VODKA wrote them (textureDetail, upscalerMode...).
    pub settings: std::collections::BTreeMap<String, String>,
}

impl VramObserved {
    /// Share of samples over VODKA's target, in %.
    pub fn over_target_pct(&self) -> f64 {
        if self.total_samples == 0 { 0.0 } else { self.over_target_samples as f64 * 100.0 / self.total_samples as f64 }
    }
}

/// Reads vram-observed.json and checks it the way VODKA's launcher does before trusting it
/// (launcher/src-tauri/src/settings.rs:166-191 at v0.8.1): at most 64 KiB, schema 1, at least 3
/// windows, a budget, median ≤ peak, samples ≥ windows, over-target ≤ samples, a card and a driver.
pub fn vram_observed(bytes: &[u8]) -> Option<VramObserved> {
    if bytes.len() > 64 * 1024 {
        return None;
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let v: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let o = v.as_object()?;
    let n = |k: &str| o.get(k).and_then(|x| x.as_u64());
    let t = |k: &str| o.get(k).and_then(|x| x.as_str()).map(str::trim).unwrap_or_default().to_string();
    if n("schema")? != 1 {
        return None;
    }
    let r = VramObserved {
        gpu: t("gpu"),
        driver_version: t("driverVersion"),
        windows: n("windows")?,
        peak_used_mb: n("peakUsedMb")?,
        median_used_mb: n("medianUsedMb")?,
        median_budget_mb: n("medianBudgetMb")?,
        max_pressure_level: n("maxPressureLevel").unwrap_or(0),
        over_target_samples: n("overTargetSamples")?,
        total_samples: n("totalSamples")?,
        settings: o
            .iter()
            .filter(|(k, _)| !matches!(k.as_str(), "schema" | "gpu" | "driverVersion" | "windows" | "peakUsedMb" | "medianUsedMb" | "medianBudgetMb" | "maxPressureLevel" | "overTargetSamples" | "totalSamples"))
            .filter_map(|(k, v)| {
                let s = match v {
                    serde_json::Value::String(s) => s.clone(),
                    serde_json::Value::Number(x) => x.to_string(),
                    serde_json::Value::Bool(b) => b.to_string(),
                    _ => return None,
                };
                Some((k.chars().take(40).collect(), s.chars().take(60).collect()))
            })
            .take(40)
            .collect(),
    };
    let ok = r.windows >= 3
        && r.median_budget_mb > 0
        && r.median_used_mb <= r.peak_used_mb
        && r.total_samples >= r.windows
        && r.over_target_samples <= r.total_samples
        && !r.gpu.is_empty()
        && !r.driver_version.is_empty();
    ok.then_some(r)
}

/// The vram-observed.json beside a profile's settings.ini.
pub fn vram_observed_path(paths: &Paths, profile: crate::util::Profile) -> std::path::PathBuf {
    paths.settings_ini(profile).with_file_name("vram-observed.json")
}

pub fn read_vram_observed(paths: &Paths, profile: crate::util::Profile) -> Option<VramObserved> {
    let p = vram_observed_path(paths, profile);
    if fs::metadata(&p).ok()?.len() > 64 * 1024 {
        return None;
    }
    vram_observed(&fs::read(p).ok()?)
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
    let mut p = Parser::new();
    for raw in text.lines() {
        p.line(raw);
    }
    p.finish()
}

/// The log read line by line: what parse does to a whole text, kept between calls so a growing
/// log is only read from where it was left (see `report`).
#[derive(Clone)]
struct Parser {
    r: LogReport,
    /// The last 25 lines that are not blank.
    last: std::collections::VecDeque<String>,
    /// Every line so far was blank.
    blank: bool,
}

impl Parser {
    fn new() -> Self {
        Parser { r: LogReport { found: true, ..Default::default() }, last: Default::default(), blank: true }
    }

    fn line(&mut self, raw: &str) {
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

        let r = &mut self.r;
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
        if let Some(a) = advisor_line(l) {
            r.advisor = Some(a);
        } else if let Some(a) = alert_line(l) {
            r.alerts.push(a);
            if r.alerts.len() > 20 {
                r.alerts.remove(0);
            }
        } else if let Some(ms) = hitch_ms(l) {
            if ms >= 50.0 {
                r.hitches_50 += 1;
            }
            if ms >= 100.0 {
                r.hitches_100 += 1;
            }
            // Counted, not listed: a hitch is a figure, not a warning to read.
            return self.tail(raw, &line);
        }
        let r = &mut self.r;
        if l.contains(" WARN ") {
            r.warnings.push(compact(l));
        } else if l.contains(" ERROR ") || l.contains("panicked") {
            r.errors.push(compact(l));
        }
        if l.starts_with("exit ") || l.contains("title: ending") {
            r.exit_line = compact(l);
        }
        if r.warnings.len() > 60 {
            r.warnings.remove(0);
        }
        self.tail(raw, &line);
    }

    fn tail(&mut self, raw: &str, line: &str) {
        if !raw.trim().is_empty() {
            self.blank = false;
            self.last.push_back(compact(line));
            if self.last.len() > 25 {
                self.last.pop_front();
            }
        }
    }

    fn finish(mut self) -> LogReport {
        self.r.last_lines = self.last.into_iter().collect();
        self.r.summary = summarize(&self.r.samples);
        self.r
    }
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

/// The report of the whole log, what parse(read_log_text) gives. play.log only grows while
/// the game runs (a line of fps every 5 s, hours of them), so what was already parsed is kept
/// and only the new complete lines are read; play.log.err is small and read whole each time.
pub fn report(paths: &Paths) -> LogReport {
    let log = paths.logs().join("play.log");
    match follow(&log) {
        Some(r) => r,
        None => match read_log_text(paths) {
            Some((t, m)) => {
                let mut r = parse(&t);
                r.modified = m;
                r
            }
            None => LogReport::default(),
        },
    }
}

/// What `report` keeps of the play.log it read last.
struct Followed {
    log: std::path::PathBuf,
    /// The file's first bytes (up to HEAD): a new log in its place starts differently.
    head: Vec<u8>,
    /// Bytes parsed so far: always the end of a complete line.
    offset: u64,
    parser: Parser,
}

const HEAD: usize = 4096;
static FOLLOWED: std::sync::Mutex<Option<Followed>> = std::sync::Mutex::new(None);

/// `report` reading play.log from where it was left. None: play.log cannot be read this way
/// (missing, UTF-16), and the whole-file path decides.
fn follow(log: &std::path::Path) -> Option<LogReport> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = fs::File::open(log).ok()?;
    let meta = f.metadata().ok()?;
    let len = meta.len();
    let mut head = vec![0u8; HEAD.min(len as usize)];
    f.read_exact(&mut head).ok()?;
    if head.starts_with(&[0xFF, 0xFE]) {
        return None;
    }
    let mut kept = FOLLOWED.lock().unwrap();
    let same = kept.as_ref().is_some_and(|k| k.log == log && k.offset <= len && head.starts_with(&k.head[..k.head.len().min(k.offset as usize)]));
    if !same {
        *kept = Some(Followed { log: log.to_path_buf(), head: vec![], offset: 0, parser: Parser::new() });
    }
    let k = kept.as_mut()?;
    f.seek(SeekFrom::Start(k.offset)).ok()?;
    let mut new = vec![];
    f.read_to_end(&mut new).ok()?;
    let at_start = k.offset == 0;
    let (complete, partial) = match new.iter().rposition(|&b| b == b'\n') {
        Some(i) => new.split_at(i + 1),
        None => new.split_at(0),
    };
    // decode_text: the UTF-8 mark goes, only at the very start of the file
    let bom = |b: &[u8], start: bool| -> String {
        let b = if start { b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b) } else { b };
        String::from_utf8_lossy(b).into_owned()
    };
    for raw in bom(complete, at_start).lines() {
        k.parser.line(raw);
    }
    k.offset += complete.len() as u64;
    k.head = head[..head.len().min(k.offset as usize)].to_vec();
    // the unfinished last line and play.log.err: parsed on a copy, they change next time
    let mut tail = bom(partial, at_start && complete.is_empty());
    if let Ok(b) = fs::read(log.with_extension("log.err")) {
        tail.push('\n');
        tail.push_str(&decode_text(&b));
    }
    let mut p = k.parser.clone();
    drop(kept);
    for raw in tail.lines() {
        p.line(raw);
    }
    if p.blank {
        return Some(LogReport::default());
    }
    let mut r = p.finish();
    r.modified = meta.modified().ok().map(|t| {
        let dt: chrono::DateTime<chrono::Local> = t.into();
        dt.format("%Y-%m-%d %H:%M").to_string()
    });
    Some(r)
}

/// What «jugar» shows while the game runs, polled every few seconds: the summary, the last
/// sample and the last pacing line, without the whole history.
pub fn lite(mut r: LogReport) -> LogReport {
    fn keep_last<T>(v: &mut Vec<T>) {
        let n = v.len();
        v.drain(..n.saturating_sub(1));
    }
    keep_last(&mut r.samples);
    keep_last(&mut r.pacing);
    r.warnings.clear();
    r.errors.clear();
    r.last_lines.clear();
    r
}

#[cfg(test)]
mod vodka_tests {
    use super::*;

    #[test]
    fn advisor_alerts_and_hitches_are_read() {
        let log = "2026-12-19T10:00:00Z  INFO larp_gpu::overlay::advisor: performance advisor: configuration estimate config_fit=tight est_gb=7.42 budget_gb=7.10 arch=blackwell observed_fit=over used_gb=7.35 features=[rr,frame_warp,dlss_preset=K]\n\
2026-12-19T10:05:00Z  INFO larp_gpu::overlay::advisor: performance advisor: alert shown kind=Vram config_fit=over observed_fit=over budget_gb=7.10 used_gb=7.40 summary=\"Graphics memory is full\"\n\
2026-12-19T10:06:00Z  INFO larp_gpu::overlay::advisor: performance advisor: alert shown kind=Shaders summary=\"Shaders are still compiling\"\n\
2026-12-19T10:06:01Z  INFO larp_gpu::overlay::advisor: performance advisor: alert shown kind=Other summary=x\n\
2026-12-19T10:07:00Z  WARN larp_gpu::host: hitch: frame interval exceeded threshold dt_ms=62.5 present_ms=1.0 draws=1200\n\
2026-12-19T10:07:01Z  WARN larp_gpu::host: hitch: frame interval exceeded threshold dt_ms=130.0 present_ms=1.0\n\
2026-12-19T10:07:02Z  WARN larp_gpu::host: something else\n";
        let r = parse(log);
        let a = r.advisor.unwrap();
        assert_eq!((a.config_fit.as_str(), a.est_gb, a.budget_gb, a.observed_fit.as_str(), a.used_gb), ("tight", Some(7.42), Some(7.10), "over", Some(7.35)));
        assert_eq!(a.features, ["rr", "frame_warp", "dlss_preset=K"]);
        assert_eq!(r.alerts.iter().map(|a| a.kind.as_str()).collect::<Vec<_>>(), ["Vram", "Shaders"]);
        assert_eq!(r.alerts[0].summary, "Graphics memory is full");
        assert_eq!((r.hitches_50, r.hitches_100), (2, 1));
        assert_eq!(r.warnings.len(), 1, "hitches are counted, not listed");
        assert_eq!(pacing_figures(&[Pacing { frames: 100, median: 16.0, p99: 30.0, ..Default::default() }, Pacing { frames: 300, median: 20.0, p99: 40.0, ..Default::default() }]), (Some(19.0), Some(37.5)));
        assert_eq!(pacing_figures(&[]), (None, None));
    }

    #[test]
    fn vram_observed_is_checked_like_vodka() {
        let good = br#"{"schema":1,"gpu":"NVIDIA GeForce RTX 5070 Laptop GPU","driverVersion":"621.24","console":"series-s","textureDetail":"full","upscalerMode":"quality","frameWarp":false,"windows":12,"peakUsedMb":7600,"medianUsedMb":6900,"medianBudgetMb":7200,"maxPressureLevel":1,"overTargetSamples":30,"totalSamples":600}"#;
        let v = vram_observed(good).unwrap();
        assert_eq!((v.peak_used_mb, v.median_budget_mb, v.max_pressure_level), (7600, 7200, 1));
        assert_eq!(v.over_target_pct(), 5.0);
        assert_eq!(v.settings.get("textureDetail").map(String::as_str), Some("full"));
        assert_eq!(v.settings.get("frameWarp").map(String::as_str), Some("false"));
        let mut bom = vec![0xEF, 0xBB, 0xBF];
        bom.extend_from_slice(good);
        assert!(vram_observed(&bom).is_some());
        let bad = |from: &str, to: &str| vram_observed(String::from_utf8_lossy(good).replace(from, to).as_bytes());
        assert!(bad("\"schema\":1", "\"schema\":2").is_none());
        assert!(bad("\"windows\":12", "\"windows\":2").is_none());
        assert!(bad("\"medianBudgetMb\":7200", "\"medianBudgetMb\":0").is_none());
        assert!(bad("\"medianUsedMb\":6900", "\"medianUsedMb\":9000").is_none());
        assert!(bad("\"overTargetSamples\":30", "\"overTargetSamples\":601").is_none());
        assert!(bad("\"totalSamples\":600", "\"totalSamples\":5").is_none());
        assert!(bad("\"driverVersion\":\"621.24\"", "\"driverVersion\":\" \"").is_none());
        assert!(bad("\"gpu\":", "\"card\":").is_none());
        assert!(vram_observed(b"not json").is_none());
        let mut big = good.to_vec();
        big.resize(64 * 1024 + 1, b' ');
        assert!(vram_observed(&big).is_none());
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

#[cfg(test)]
mod follow_tests {
    use super::*;
    use std::io::Write;

    fn same(a: &LogReport, b: &LogReport) {
        let j = |r: &LogReport| {
            let mut v = serde_json::to_value(r).unwrap();
            v.as_object_mut().unwrap().remove("modified");
            v
        };
        assert_eq!(j(a), j(b));
    }

    #[test]
    fn a_growing_log_reads_as_the_whole_file_does() {
        let d = std::env::temp_dir().join(format!("ocaso-perf-follow-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let log = d.join("play.log");
        let err = d.join("play.log.err");
        let whole = |extra_err: Option<&str>| {
            let mut t = decode_text(&fs::read(&log).unwrap());
            if let Some(e) = extra_err {
                t.push('\n');
                t.push_str(e);
            }
            if t.trim().is_empty() { LogReport::default() } else { parse(&t) }
        };
        let fps = |i: u32| format!("2026-12-09T18:{:02}:00Z  INFO larp_gpu::host: {}.5 fps, 16.6 ms/frame (x; 9.1 ms on the GPU, the card about {}% busy), 1200 draws/frame\n", i % 60, 40 + i, 50 + i);
        let mem = "card's own in use 5000 MB of a budget of 7000 MB, the PC's shared with the card in use 300 MB\n";
        let pace = "times between presents over 300 frames: shortest 5.0 ms, median 16.7, 95th percentile 20.1, 99th 25.0, longest 40.0\n";
        let mut chunks: Vec<String> = vec!["\u{feff}build 1.3.0\ngpu RTX\n".into(), "dlss frame generation by DLSSG: available: yes\n".into(), "nvidia shader heap: 1024 MiB\n".into()];
        for i in 0..90 {
            chunks.push(fps(i));
            chunks.push(mem.into());
            chunks.push(format!("2026 WARN something {i}\n"));
            if i % 7 == 0 {
                chunks.push(pace.into());
                chunks.push(format!("2026 ERROR bad {i}\n"));
            }
        }
        // half lines too: written in two pieces
        let piece = fps(99);
        let (a, b) = piece.split_at(30);
        chunks.push(a.into());
        chunks.push(b.into());
        chunks.push("\x1b[2mexit 0\x1b[0m".into());

        fs::write(&log, b"").unwrap();
        assert!(!report_at(&log).found, "an empty log is no log");
        for (n, c) in chunks.iter().enumerate() {
            fs::OpenOptions::new().append(true).open(&log).unwrap().write_all(c.as_bytes()).unwrap();
            if n % 3 == 0 {
                fs::write(&err, "thread 'main' panicked at x\n").unwrap();
                same(&report_at(&log), &whole(Some("thread 'main' panicked at x\n")));
                fs::remove_file(&err).unwrap();
            }
            same(&report_at(&log), &whole(None));
        }
        let r = report_at(&log);
        assert_eq!(r.warnings.len(), 60);
        assert_eq!(r.last_lines.len(), 25);
        assert_eq!(r.build, "1.3.0");
        // a new game writes a new log in its place: read again from the start
        fs::write(&log, fps(1)).unwrap();
        same(&report_at(&log), &whole(None));
        assert_eq!(report_at(&log).samples.len(), 1);
        let l = lite(report_at(&log));
        assert_eq!((l.samples.len(), l.pacing.len(), l.warnings.len()), (1, 0, 0));
        let _ = fs::remove_dir_all(&d);
    }

    fn report_at(log: &std::path::Path) -> LogReport {
        follow(log).unwrap()
    }
}
