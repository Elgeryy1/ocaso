//! Where ports publish their releases, read without an account: GitHub's REST API and Gitea/Forgejo
//! forges (/api/v1), which answer releases with the same fields (Gitea gives no `digest`).
//!
//! GitHub allows 60 requests an hour per internet connection, shared by everything on it. Every
//! answer, from any forge, is kept on disk with its ETag. A repeat within ten minutes is served
//! from disk; a later one asks "changed since?", and a 304 answer does not count against the limit.
//! When a forge refuses (limit spent, no network), the last good answer is used, so a spent limit
//! never stops Ocaso from showing what it already knew.
//!
//! Since Take-Two's DMCA notice of 15 December 2026, GitHub answers 451 for LarpCity, Darner and
//! ReVIctory, which moved to forges of their own. A port has an ordered list of sources (its own
//! forge first, then copies); `first` asks them in order and says why it used a later one.

use crate::util::err;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const FRESH: Duration = Duration::from_secs(10 * 60);

/// The sentence for a project GitHub took down (HTTP 451, "Unavailable For Legal Reasons").
pub const LEGAL_BLOCK: &str = "GitHub ha bloqueado este proyecto por una reclamación legal";

/// Why a request gave nothing: the HTTP status (0 when there was no answer) and a sentence.
#[derive(Debug, Clone)]
pub struct Refused {
    pub status: u16,
    pub msg: String,
}

/// The kind of forge that serves a project's releases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Forge {
    GitHub,
    /// Gitea or Forgejo: the same /api/v1.
    Gitea,
}

/// Where one project's releases can be read and downloaded from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    pub forge: Forge,
    /// "github.com", "git.larpcity.xyz"...
    pub host: &'static str,
    /// owner/repo on that host.
    pub repo: &'static str,
    /// Other hosts a download from here is redirected to (its file server).
    pub cdn: &'static [&'static str],
    /// A copy of the project kept by someone else (a mirror bot), not its own publication.
    pub copy: bool,
}

/// GitHub's file servers for release downloads.
const GITHUB_CDN: &[&str] = &["objects.githubusercontent.com", "release-assets.githubusercontent.com", "uploads.github.com"];
/// git.gtahub.st serves its release files from lucia.st.
pub const GTAHUB_CDN: &[&str] = &["lucia.st"];

impl Source {
    pub const fn github(repo: &'static str) -> Source {
        Source { forge: Forge::GitHub, host: "github.com", repo, cdn: GITHUB_CDN, copy: false }
    }

    /// A Gitea/Forgejo forge where the project publishes its own releases.
    pub const fn gitea(host: &'static str, repo: &'static str, cdn: &'static [&'static str]) -> Source {
        Source { forge: Forge::Gitea, host, repo, cdn, copy: false }
    }

    /// A Gitea/Forgejo copy of the project made by someone else.
    pub const fn gitea_copy(host: &'static str, repo: &'static str, cdn: &'static [&'static str]) -> Source {
        Source { forge: Forge::Gitea, host, repo, cdn, copy: true }
    }

    /// The name the player reads: "GitHub" or the forge's host.
    pub fn label(&self) -> &'static str {
        match self.forge {
            Forge::GitHub => "GitHub",
            Forge::Gitea => self.host,
        }
    }

    fn api(&self) -> String {
        match self.forge {
            Forge::GitHub => format!("https://api.github.com/repos/{}", self.repo),
            Forge::Gitea => format!("https://{}/api/v1/repos/{}", self.host, self.repo),
        }
    }

    /// The API address of the latest stable release.
    pub fn latest_url(&self) -> String {
        format!("{}/releases/latest", self.api())
    }

    /// The API address of the newest `n` releases (Gitea caps a page at 50).
    pub fn list_url(&self, n: u32) -> String {
        match self.forge {
            Forge::GitHub => format!("{}/releases?per_page={n}", self.api()),
            Forge::Gitea => format!("{}/releases?limit={n}", self.api()),
        }
    }

    /// The project's page: https://<host>/<owner>/<repo>.
    pub fn page(&self) -> String {
        format!("https://{}/{}", self.host, self.repo)
    }

    /// https://<host>/<owner>/<repo>/releases: release pages are `<this>/tag/<tag>`, files `<this>/download/<tag>/<name>`.
    pub fn releases_page(&self) -> String {
        format!("{}/releases", self.page())
    }

    /// Whether `url` is a release file of this project on this forge: https, this host, no port, no
    /// user, no query, and exactly `/<owner>/<repo>/releases/download/<tag>/<file>`, written the way
    /// the forge writes it (nothing a URL parser would have to normalise, such as `..`).
    pub fn owns_download(&self, url: &str) -> bool {
        let Ok(u) = reqwest::Url::parse(url) else { return false };
        if u.as_str() != url || u.scheme() != "https" || u.host_str() != Some(self.host) || u.port().is_some() {
            return false;
        }
        if !u.username().is_empty() || u.password().is_some() || u.query().is_some() || u.fragment().is_some() {
            return false;
        }
        let prefix = format!("/{}/releases/download/", self.repo);
        let Some(rest) = u.path().strip_prefix(&prefix) else { return false };
        let parts: Vec<&str> = rest.split('/').collect();
        parts.len() == 2 && parts.iter().all(|p| !p.is_empty() && *p != "." && *p != "..")
    }

    /// Whether a download from this source may go on to `url` (a redirect): https, to this host or
    /// its file servers.
    pub fn may_redirect_to(&self, url: &reqwest::Url) -> bool {
        url.scheme() == "https"
            && url.host_str().is_some_and(|h| h == self.host || self.cdn.contains(&h) || (self.forge == Forge::GitHub && h == "api.github.com"))
    }
}

#[derive(Serialize, Deserialize)]
struct Entry {
    etag: String,
    body: String,
}

fn cache_file(url: &str) -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    let key: String = Sha256::digest(url.as_bytes()).iter().take(12).map(|b| format!("{b:02x}")).collect();
    Some(PathBuf::from(base).join("es.ocaso.launcher").join("github").join(format!("{key}.json")))
}

fn read_cache(url: &str) -> Option<Entry> {
    cache_file(url).and_then(|f| fs::read(f).ok()).and_then(|b| serde_json::from_slice(&b).ok())
}

fn save(file: &Option<PathBuf>, entry: &Entry) {
    if let Some(f) = file {
        if let Some(dir) = f.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if let Ok(b) = serde_json::to_vec(entry) {
            let _ = fs::write(f, b);
        }
    }
}

/// The sentence for a spent limit: when it comes back, from GitHub's own reset time.
pub fn limit_message(reset_epoch: Option<u64>) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    match reset_epoch.filter(|r| *r > now) {
        Some(r) => format!(
            "GitHub deja 60 consultas por hora sin cuenta y desde tu conexión ya se han gastado: vuelve a probar en {} min",
            (r - now).div_ceil(60)
        ),
        None => "GitHub deja 60 consultas por hora sin cuenta y desde tu conexión ya se han gastado: vuelve a probar en un rato".into(),
    }
}

/// GET an api.github.com URL, with the disk cache above. A project GitHub took down (451) is an
/// error, never its old cached answer: its files cannot be downloaded from there any more.
pub fn get(url: &str) -> Result<String, Refused> {
    fetch(url, Forge::GitHub, true)
}

/// GET a forge's API URL with the disk cache. `stale`: when the forge cannot answer, give its last
/// good answer instead of an error.
fn fetch(url: &str, forge: Forge, stale: bool) -> Result<String, Refused> {
    let who = match forge {
        Forge::GitHub => "GitHub".to_string(),
        Forge::Gitea => reqwest::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_else(|| "la forja".into()),
    };
    let file = cache_file(url);
    let cached: Option<Entry> = read_cache(url);
    let age = file.as_ref().and_then(|f| fs::metadata(f).ok()).and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok());
    if let (Some(c), Some(a)) = (&cached, age) {
        if a < FRESH {
            return Ok(c.body.clone());
        }
    }
    let fallback = |e: Refused, cached: Option<Entry>| if stale { cached.map(|c| c.body).ok_or(e) } else { Err(e) };
    let client = reqwest::blocking::Client::builder()
        .user_agent(concat!("Ocaso/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| Refused { status: 0, msg: err("preparar la conexión")(e) })?;
    let accept = match forge {
        Forge::GitHub => "application/vnd.github+json",
        Forge::Gitea => "application/json",
    };
    let mut req = client.get(url).header("Accept", accept);
    if let Some(c) = cached.as_ref().filter(|c| !c.etag.is_empty()) {
        req = req.header("If-None-Match", &c.etag);
    }
    let resp = match req.send() {
        Ok(r) => r,
        Err(e) => return fallback(Refused { status: 0, msg: format!("no se pudo conectar con {who} ({e})") }, cached),
    };
    let status = resp.status().as_u16();
    if status == 304 {
        if let Some(c) = cached {
            save(&file, &c); // a fresh date: the next ten minutes come from disk
            return Ok(c.body);
        }
    }
    if resp.status().is_success() {
        let etag = resp.headers().get("etag").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        let body = resp.text().map_err(|e| Refused { status, msg: err(&format!("leer la respuesta de {who}"))(e) })?;
        save(&file, &Entry { etag, body: body.clone() });
        return Ok(body);
    }
    if status == 451 {
        let msg = if forge == Forge::GitHub { format!("{LEGAL_BLOCK} (HTTP 451)") } else { format!("{who} ha bloqueado este proyecto por una reclamación legal (HTTP 451)") };
        return Err(Refused { status, msg });
    }
    let spent = resp.headers().get("x-ratelimit-remaining").and_then(|v| v.to_str().ok()) == Some("0");
    let reset = resp.headers().get("x-ratelimit-reset").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok());
    let e = if forge == Forge::GitHub && (status == 403 || status == 429) && spent {
        Refused { status, msg: limit_message(reset) }
    } else {
        Refused { status, msg: format!("{who} respondió con un error (HTTP {status})") }
    };
    fallback(e, cached)
}

/// An answer from one of a project's sources.
#[derive(Debug, Clone)]
pub struct Answer {
    pub body: String,
    pub source: Source,
    /// Why it comes from a later source ("" when the first one answered): a sentence for the player.
    pub note: String,
}

/// Asks a project's sources in order (`url_of` gives the API address on each) and returns the first
/// answer. Every source is asked live first (or from its ten-minute cache); only when none answers
/// is the last good answer of any of them used, never that of a source that took the project down.
pub fn first(sources: &[Source], url_of: impl Fn(&Source) -> String) -> Result<Answer, Refused> {
    first_with(sources, url_of, |url, forge| fetch(url, forge, false), |url| read_cache(url).map(|c| c.body))
}

fn first_with(
    sources: &[Source],
    url_of: impl Fn(&Source) -> String,
    live: impl Fn(&str, Forge) -> Result<String, Refused>,
    cached: impl Fn(&str) -> Option<String>,
) -> Result<Answer, Refused> {
    let mut refused: Vec<(Source, Refused)> = vec![];
    for s in sources {
        match live(&url_of(s), s.forge) {
            Ok(body) => return Ok(Answer { body, source: *s, note: note_for(&refused, s) }),
            Err(e) => refused.push((*s, e)),
        }
    }
    for s in sources {
        if refused.iter().any(|(r, e)| r == s && e.status == 451) {
            continue;
        }
        if let Some(body) = cached(&url_of(s)) {
            return Ok(Answer { body, source: *s, note: note_for(&refused, s) });
        }
    }
    Err(combine(refused))
}

/// Why `used` answered instead of the sources before it.
fn note_for(refused: &[(Source, Refused)], used: &Source) -> String {
    let before: Vec<&(Source, Refused)> = refused.iter().filter(|(s, _)| s != used).collect();
    if before.iter().any(|(s, e)| s.forge == Forge::GitHub && e.status == 451) {
        return format!("{LEGAL_BLOCK}; Ocaso lo baja de {}", used.label());
    }
    match before.first() {
        Some((s, _)) => format!("{} no responde ahora; Ocaso lo baja de {}", s.label(), used.label()),
        None => String::new(),
    }
}

/// One error for every source that failed: the first one's status, and what each said.
fn combine(refused: Vec<(Source, Refused)>) -> Refused {
    match refused.len() {
        0 => Refused { status: 0, msg: "no hay de dónde descargarlo".into() },
        1 => refused.into_iter().next().map(|(_, e)| e).unwrap(),
        _ => Refused {
            status: refused[0].1.status,
            msg: refused.iter().map(|(_, e)| e.msg.clone()).collect::<Vec<_>>().join("; "),
        },
    }
}

/// The SHA-256 a SHA256SUMS.txt gives for `name`: a line `<hash>  <name>`, the name maybe with `*`
/// or a folder before it, the hash in either case (LarpCity writes it in capitals). Lines that only
/// describe a file inside a package (`<hash>  larp.exe (Windows NVIDIA)`) never match a file name.
pub fn sum_for(sums: &str, name: &str) -> Option<String> {
    sums.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).find_map(|l| {
        let (hash, rest) = l.split_once(char::is_whitespace)?;
        let file = rest.trim().trim_start_matches('*');
        let base = file.rsplit(['/', '\\']).next().unwrap_or(file);
        (is_sha256(hash) && (file.eq_ignore_ascii_case(name) || base.eq_ignore_ascii_case(name))).then(|| hash.to_ascii_lowercase())
    })
}

/// The SHA-256 a release's notes give for `name`, as Darner writes it: a line
/// `sha256 of darner.exe: <hex>` (maybe in a list, with backticks or bold).
pub fn notes_sum_for(notes: &str, name: &str) -> Option<String> {
    notes.lines().find_map(|l| {
        let clean: String = l.chars().filter(|c| !matches!(c, '`' | '*')).collect();
        let clean = clean.trim().trim_start_matches(['-', '>', ' ']).trim();
        let low = clean.to_ascii_lowercase();
        let rest = low.strip_prefix("sha256 of ").or_else(|| low.strip_prefix("sha-256 of "))?;
        let (file, hash) = rest.split_once(':')?;
        let hash = hash.trim();
        (file.trim().eq_ignore_ascii_case(name) && is_sha256(hash)).then(|| hash.to_string())
    })
}

pub fn is_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limit_sentence_says_when() {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        assert!(limit_message(Some(now + 600)).ends_with("en 10 min"), "{}", limit_message(Some(now + 600)));
        assert!(limit_message(None).ends_with("en un rato"));
        assert!(limit_message(Some(now - 5)).ends_with("en un rato"));
    }

    const LARP: Source = Source::gitea("git.larpcity.xyz", "larpcity/larp", &[]);
    const COPY: Source = Source::gitea_copy("git.gtahub.st", "github/git.larpcity.xyz--larpcity--larp", GTAHUB_CDN);
    const GH: Source = Source::github("skuza-oss/vodka");

    #[test]
    fn addresses_of_each_forge() {
        assert_eq!(GH.latest_url(), "https://api.github.com/repos/skuza-oss/vodka/releases/latest");
        assert_eq!(GH.list_url(100), "https://api.github.com/repos/skuza-oss/vodka/releases?per_page=100");
        assert_eq!(LARP.latest_url(), "https://git.larpcity.xyz/api/v1/repos/larpcity/larp/releases/latest");
        assert_eq!(LARP.list_url(50), "https://git.larpcity.xyz/api/v1/repos/larpcity/larp/releases?limit=50");
        assert_eq!(COPY.releases_page(), "https://git.gtahub.st/github/git.larpcity.xyz--larpcity--larp/releases");
        assert_eq!(GH.label(), "GitHub");
        assert_eq!(COPY.label(), "git.gtahub.st");
    }

    #[test]
    fn only_this_projects_release_files() {
        assert!(LARP.owns_download("https://git.larpcity.xyz/larpcity/larp/releases/download/v1.3.1/larp-v1.3.1-windows-FULL.zip"));
        assert!(GH.owns_download("https://github.com/skuza-oss/vodka/releases/download/v0.8.1/vodka-win64.zip"));
        for bad in [
            "http://git.larpcity.xyz/larpcity/larp/releases/download/v1.3.1/a.zip",
            "https://git.larpcity.xyz.evil.com/larpcity/larp/releases/download/v1.3.1/a.zip",
            "https://git.larpcity.xyz:8443/larpcity/larp/releases/download/v1.3.1/a.zip",
            "https://x@git.larpcity.xyz/larpcity/larp/releases/download/v1.3.1/a.zip",
            "https://git.larpcity.xyz/larpcity/larp/releases/download/v1.3.1/a.zip?x=1",
            "https://git.larpcity.xyz/larpcity/larp/releases/download/v1.3.1/../../../other/a.zip",
            "https://git.larpcity.xyz/larpcity/larp/releases/download/a.zip",
            "https://git.larpcity.xyz/larpcity/larp/releases/download/v1/x/a.zip",
            "https://git.larpcity.xyz/larpcity/larp-fork/releases/download/v1.3.1/a.zip",
            "https://github.com/larpcity/larp/releases/download/v1.3.1/a.zip",
        ] {
            assert!(!LARP.owns_download(bad), "{bad}");
        }
        let to = |u: &str| reqwest::Url::parse(u).unwrap();
        assert!(COPY.may_redirect_to(&to("https://lucia.st/releases/x/v1/a.zip")));
        assert!(!LARP.may_redirect_to(&to("https://lucia.st/releases/x/v1/a.zip")));
        assert!(GH.may_redirect_to(&to("https://release-assets.githubusercontent.com/x")));
        assert!(!GH.may_redirect_to(&to("http://github.com/x")));
    }

    fn refuse(status: u16) -> Refused {
        Refused { status, msg: format!("HTTP {status}") }
    }

    #[test]
    fn the_next_source_answers_when_one_fails() {
        // GitHub took VODKA down: its copy answers, and the player is told why.
        let a = first_with(&[GH, COPY], |s| s.latest_url(), |url, _| if url.contains("api.github.com") { Err(refuse(451)) } else { Ok("copia".into()) }, |_| Some("vieja".into())).unwrap();
        assert_eq!(a.body, "copia");
        assert_eq!(a.source, COPY);
        assert_eq!(a.note, "GitHub ha bloqueado este proyecto por una reclamación legal; Ocaso lo baja de git.gtahub.st");
        // The first answers: no note, the others are not asked.
        let a = first_with(&[LARP, COPY], |s| s.latest_url(), |url, _| if url.contains("larpcity.xyz/api") { Ok("oficial".into()) } else { panic!("not asked") }, |_| None).unwrap();
        assert_eq!((a.body.as_str(), a.source, a.note.as_str()), ("oficial", LARP, ""));
        // A network error or a 5xx moves on too.
        let a = first_with(&[LARP, COPY], |s| s.latest_url(), |url, _| if url.contains("larpcity.xyz/api") { Err(refuse(502)) } else { Ok("copia".into()) }, |_| None).unwrap();
        assert_eq!(a.source, COPY);
        assert_eq!(a.note, "git.larpcity.xyz no responde ahora; Ocaso lo baja de git.gtahub.st");
    }

    #[test]
    fn with_nobody_answering_the_last_good_answer_is_used_but_never_a_taken_down_one() {
        let a = first_with(&[LARP, COPY], |s| s.latest_url(), |_, _| Err(refuse(0)), |url| url.contains("gtahub").then(|| "guardada".into())).unwrap();
        assert_eq!((a.body.as_str(), a.source), ("guardada", COPY));
        let e = first_with(&[GH], |s| s.latest_url(), |_, _| Err(refuse(451)), |_| Some("de antes del bloqueo".into())).unwrap_err();
        assert_eq!(e.status, 451);
        let e = first_with(&[LARP, COPY], |s| s.latest_url(), |url, _| Err(if url.contains("git.larpcity.xyz/api") { refuse(404) } else { refuse(0) }), |_| None).unwrap_err();
        assert_eq!(e.status, 404, "the first source's status: a 404 still means «no releases»");
        assert_eq!(e.msg, "HTTP 404; HTTP 0");
    }

    #[test]
    fn checksums_from_sha256sums_and_from_notes() {
        let up = "646510D49837CAD8B7EFC6ADB5B48A7E1ABCAD36DA95A07BEE05CDE66E6DD7A8";
        let sums = format!(
            "{up}  larp-v1.3.1-windows-FULL.zip\r\n8E0461E4868939D031B71E47AA9490D1A5B1C22535F41941280DB9664EA2DA96  larp.exe (Windows NVIDIA)\n{}  *dist/vodka-win64.zip\n",
            "b".repeat(64)
        );
        assert_eq!(sum_for(&sums, "larp-v1.3.1-windows-FULL.zip").unwrap(), up.to_lowercase());
        assert_eq!(sum_for(&sums, "vodka-win64.zip").unwrap(), "b".repeat(64));
        assert_eq!(sum_for(&sums, "larp.exe"), None, "a line about a file inside a package is not a file");
        assert_eq!(sum_for(&sums, "windows-FULL.zip"), None, "the whole name, not its end");
        assert_eq!(sum_for("xyz  a.zip", "a.zip"), None);

        let h = "dfe3e0fd14f86529e57b4c49b3ea244df8e13edc8ba3a00cc1e81e2019b6f7d7";
        let notes = format!("## Darner\r\n- Rideshare jobs: fixed.\r\n\r\nsha256 of darner.exe: {h}\r\n");
        assert_eq!(notes_sum_for(&notes, "darner.exe").unwrap(), h);
        assert_eq!(notes_sum_for(&format!("- **SHA256 of `darner.exe`:** `{}`", h.to_uppercase()), "darner.exe").unwrap(), h);
        assert_eq!(notes_sum_for(&notes, "victory.exe"), None);
        assert_eq!(notes_sum_for("sha256 of darner.exe: abc", "darner.exe"), None);
        assert_eq!(notes_sum_for("Rideshare fixes, no hash here", "darner.exe"), None);
    }
}
