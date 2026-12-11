//! Ocaso's own versions: two channels and any published version, from its GitHub releases.
//!
//! Every release of github.com/Elgeryy1/ocaso carries its installer, its signature and a
//! latest.json naming both. A beta is a release marked "pre-release" on GitHub; the stable channel
//! never sees it (releases/latest skips pre-releases, so Ocaso 2.1.9 and older stay on stable).
//! Installing a version, newer or older, goes through Tauri's updater with that release's own
//! latest.json: the installer is checked against Ocaso's public key before it runs.

use crate::util::{err, Res};
use serde::{Deserialize, Serialize};

pub const REPO: &str = "Elgeryy1/ocaso";

#[derive(Serialize, Clone, Debug)]
pub struct Release {
    pub version: String,
    /// Marked "pre-release" on GitHub: the beta channel's.
    pub beta: bool,
    /// dd/mm/yyyy
    pub date: String,
    /// Its release notes (markdown).
    pub notes: String,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

/// "2.1.10" -> [2, 1, 10]; None for anything else.
pub fn parse_version(v: &str) -> Option<Vec<u64>> {
    let v = v.trim().trim_start_matches('v');
    let parts: Option<Vec<u64>> = v.split('.').map(|p| p.parse().ok()).collect();
    parts.filter(|p| p.len() == 3)
}

pub fn newer(a: &str, b: &str) -> bool {
    match (parse_version(a), parse_version(b)) {
        (Some(x), Some(y)) => x > y,
        _ => false,
    }
}

fn from_github(list: Vec<GhRelease>) -> Vec<Release> {
    let mut v: Vec<Release> = list
        .into_iter()
        .filter(|r| !r.draft && r.assets.iter().any(|a| a.name == "latest.json"))
        .filter_map(|r| {
            let version = r.tag_name.trim_start_matches('v').to_string();
            parse_version(&version)?;
            let date = r.published_at.as_deref().and_then(|d| chrono::DateTime::parse_from_rfc3339(d).ok()).map(|d| d.format("%d/%m/%Y").to_string()).unwrap_or_default();
            Some(Release { version, beta: r.prerelease, date, notes: r.body.unwrap_or_default() })
        })
        .collect();
    v.sort_by(|a, b| parse_version(&b.version).cmp(&parse_version(&a.version)));
    v
}

/// The list of versions the release script keeps in the repository (docs/versiones.json, the same
/// fields as GitHub's API). raw.githubusercontent.com is not under the API's 60-an-hour limit.
fn from_repo() -> Res<Vec<GhRelease>> {
    reqwest::blocking::Client::builder()
        .user_agent(concat!("Ocaso/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(err("preparar la conexión"))?
        .get(format!("https://raw.githubusercontent.com/{REPO}/main/docs/versiones.json"))
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(err("leer la lista de versiones"))?
        .json()
        .map_err(err("leer la lista de versiones"))
}

/// Every installable version, newest first: from the repository's list, or else from GitHub's
/// API (cached, see gh.rs).
pub fn releases() -> Res<Vec<Release>> {
    if let Ok(list) = from_repo() {
        let v = from_github(list);
        if !v.is_empty() {
            return Ok(v);
        }
    }
    let body = crate::gh::get(&format!("https://api.github.com/repos/{REPO}/releases?per_page=60"))
        .map_err(|e| format!("no se pudo leer las versiones de Ocaso en GitHub: {}", e.msg))?;
    let list: Vec<GhRelease> = serde_json::from_str(&body).map_err(err("leer las versiones de Ocaso"))?;
    Ok(from_github(list))
}

/// The newest version of a channel: stable sees releases only, beta sees betas and releases.
pub fn newest<'a>(list: &'a [Release], channel: &str) -> Option<&'a Release> {
    list.iter().find(|r| channel == "beta" || !r.beta)
}

/// The update to offer now: the channel's newest, when it is newer than what runs.
pub fn offer<'a>(list: &'a [Release], channel: &str, current: &str) -> Option<&'a Release> {
    newest(list, channel).filter(|r| newer(&r.version, current))
}

/// Where a version's own latest.json is.
pub fn manifest_url(version: &str) -> Res<String> {
    parse_version(version).ok_or("versión no válida")?;
    Ok(format!("https://github.com/{REPO}/releases/download/v{version}/latest.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rel(tag: &str, pre: bool, json: bool) -> GhRelease {
        GhRelease {
            tag_name: tag.into(),
            prerelease: pre,
            draft: false,
            published_at: Some("2026-12-11T10:00:00Z".into()),
            body: Some("notas".into()),
            assets: if json { vec![GhAsset { name: "latest.json".into() }] } else { vec![] },
        }
    }

    #[test]
    fn channels_pick_the_right_version() {
        let list = from_github(vec![rel("v2.1.9", false, true), rel("v2.1.11", true, true), rel("v2.1.10", false, true), rel("v2.0.0", false, false), rel("v2.2.x", false, true)]);
        assert_eq!(list.iter().map(|r| r.version.as_str()).collect::<Vec<_>>(), ["2.1.11", "2.1.10", "2.1.9"], "sorted, only installable ones");
        assert_eq!(newest(&list, "estable").unwrap().version, "2.1.10");
        assert_eq!(newest(&list, "beta").unwrap().version, "2.1.11");
        assert_eq!(offer(&list, "estable", "2.1.9").unwrap().version, "2.1.10");
        assert!(offer(&list, "estable", "2.1.11").is_none(), "a beta user going back to stable is never pushed an older version");
        assert!(offer(&list, "beta", "2.1.11").is_none());
        assert!(newer("2.1.10", "2.1.9") && !newer("2.1.9", "2.1.10"));
        assert_eq!(list[0].date, "11/12/2026");
        assert!(manifest_url("../x").is_err());
        assert_eq!(manifest_url("2.1.10").unwrap(), "https://github.com/Elgeryy1/ocaso/releases/download/v2.1.10/latest.json");
    }

    #[test]
    #[ignore = "reads Ocaso's releases from GitHub"]
    fn real_releases() {
        let list = releases().unwrap();
        println!("{:?}", list.iter().map(|r| (&r.version, r.beta)).collect::<Vec<_>>());
        assert!(list.iter().any(|r| r.version == "2.1.9"));
    }
}
