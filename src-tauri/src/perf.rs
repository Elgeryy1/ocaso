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
        if !raw.trim().is_empty() {
            self.blank = false;
            self.last.push_back(compact(&line));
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
