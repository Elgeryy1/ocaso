//! The mod store. Its catalogue lives on GitHub (Elgeryy1/ocaso, tienda/catalogo-2.json; catalogo.json
//! stays for Ocaso 2.1.9, which does not know add-ons) so mods are
//! added there without a new Ocaso; the app only shows what the port being played can load.
//!
//! Each entry is a mod checked by hand: open source, single-player, its file a release on its own
//! GitHub repository, pinned by SHA-256. Ocaso refuses a download from anywhere else, one whose
//! hash differs, and paths that would leave the port's folder. Where its files go is what the
//! mod's own guide says for each port:
//!   * `library`: a folder of the zip that becomes a mod in Ocaso's library (enhanced\mods), put in
//!     <port>\mods by the launch sync, per profile, like any mod added by hand;
//!   * `beside_exe`: files put where the port's exe is (bin\ for LarpCity, beside vodka.exe for
//!     VODKA), such as a loader DLL. Whatever was there is backed up and comes back on removal.
//! A trainer (a menu with god mode and the like) is never loaded in co-op: its library mod is not
//! enabled there, and co-op does not start while one sits beside the exe.

use crate::util::{err, Paths, Profile, Res};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

// Catalogue files: catalogo.json (version 1) for Ocaso 2.1.9, catalogo-2.json (version 2) for
// 2.1.10 to 2.1.12, catalogo-3.json (version 3: categories, English, images, conflicts, packs,
// several versions per mod) from 2.2.0. The older ones stay as they are for those versions.
pub const CATALOG_URL: &str = "https://raw.githubusercontent.com/Elgeryy1/ocaso/main/tienda/catalogo-3.json";
pub const CATALOG_VERSION: u32 = 3;
/// 512 MiB since 3.1.1 (VI Emotes is 478 MiB); older Ocaso versions refuse a file over 256 MiB.
const MAX_DOWNLOAD: u64 = 512 * 1024 * 1024;
const MAX_IMAGE: u64 = 6 * 1024 * 1024;
/// How many versions of each mod stay downloaded, to go back to one without the internet.
const KEEP_VERSIONS: usize = 3;

pub const CATEGORIES: &[&str] = &[
    "gameplay", "vehicles", "graphics", "performance", "textures", "characters", "clothing", "sound", "roleplay", "ai", "combat", "cameras", "interface", "controllers", "maps", "menus", "frameworks", "tools",
];

#[derive(Deserialize, Serialize, Clone)]
pub struct Catalog {
    pub version: u32,
    pub mods: Vec<Entry>,
    /// Collections of mods that work together.
    #[serde(default)]
    pub packs: Vec<Pack>,
}

#[derive(Deserialize, Serialize, Clone, Default)]
pub struct Pack {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub name_en: String,
    pub about: String,
    #[serde(default)]
    pub about_en: String,
    pub mods: Vec<String>,
}

#[derive(Deserialize, Serialize, Clone, Default)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub author: String,
    /// Its GitHub repository; every download must be one of its releases.
    pub page: String,
    pub license: String,
    pub about: String,
    /// How to use it once in the game (its key, its menu).
    #[serde(default)]
    pub how: String,
    /// One of CATEGORIES.
    #[serde(default)]
    pub category: String,
    /// Picked by hand for «destacados» (never from download counts).
    #[serde(default)]
    pub featured: bool,
    /// Early or unfinished: shown under «experimentales».
    #[serde(default)]
    pub experimental: bool,
    #[serde(default)]
    pub about_en: String,
    #[serde(default)]
    pub how_en: String,
    /// Store mods it cannot be installed with.
    #[serde(default)]
    pub conflicts: Vec<String>,
    /// Pictures from the mod's own repository (the first is the cover).
    #[serde(default)]
    pub images: Vec<String>,
    /// A menu with cheats (god mode, money...): story and sandbox only, never co-op.
    #[serde(default)]
    pub trainer: bool,
    /// The file it loads through beside the exe ("xinput1_4.dll"): two mods with the same one
    /// cannot be installed together.
    #[serde(default)]
    pub loader: String,
    /// Store mods it needs installed first (a Kerosene addon needs "kerosene"). "a|b" means
    /// either one (a ViceHook plugin runs with Kerosene, which ships ViceHook, or ViceHook alone).
    #[serde(default)]
    pub requires: Vec<String>,
    /// The keys it takes in the game ("F11", "Ctrl+Shift+O"): only the ones that work anywhere (open
    /// its menu, turn it on), never the keys inside its menu. A build can say otherwise.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hotkeys: Vec<String>,
    pub builds: Vec<Build>,
}

#[derive(Deserialize, Serialize, Clone, Default)]
pub struct Build {
    /// Ocaso's port kinds it is for: "larpcity", "vodka".
    pub ports: Vec<String>,
    pub version: String,
    /// The release's date, YYYY-MM-DD.
    #[serde(default)]
    pub date: String,
    /// What changed, from the release notes.
    #[serde(default)]
    pub changelog: String,
    pub url: String,
    pub sha256: String,
    #[serde(default)]
    pub size: u64,
    /// Folder inside the zip whose content becomes the library mod ("" for none, "." for the whole zip).
    #[serde(default)]
    pub library: String,
    /// Only these zip paths (files, or folders ending in "/") go into the library; empty for all.
    #[serde(default)]
    pub library_only: Vec<String>,
    /// What goes beside the exe: files, or folders ending in "/", as paths inside the zip.
    #[serde(default)]
    pub beside_exe: Vec<String>,
    /// The part of those paths that is dropped ("bin/" puts bin/x.dll as x.dll).
    #[serde(default)]
    pub beside_base: String,
    /// A folder beside the exe they go into ("scripts/" for a VISE script).
    #[serde(default)]
    pub beside_dir: String,
    /// Settings files beside the exe that are never overwritten once there.
    #[serde(default)]
    pub keep: Vec<String>,
    /// The keys of this version, when they differ from the mod's `hotkeys`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hotkeys: Vec<String>,
}

/// What Ocaso installed, in enhanced\tienda\<id>.json.
#[derive(Deserialize, Serialize, Clone, Default)]
pub struct Installed {
    pub id: String,
    pub name: String,
    pub version: String,
    pub trainer: bool,
    pub loader: String,
    /// The library mod it made ("" for none).
    pub library_id: String,
    /// Files put beside the exe, relative to that folder.
    pub placed: Vec<String>,
    /// Files that were there before, relative, and where their copy is.
    pub backups: Vec<(String, String)>,
    /// Store mods it needs (they cannot be removed while it is in).
    #[serde(default)]
    pub requires: Vec<String>,
    /// Store mods it cannot be installed with (kept here so it holds without the catalogue).
    #[serde(default)]
    pub conflicts: Vec<String>,
    /// When it was installed, YYYY-MM-DD HH:MM.
    #[serde(default)]
    pub when: String,
    /// The files its build put in the library mod, relative to it: on an update only the others
    /// (what the mod wrote while playing) come along.
    #[serde(default)]
    pub shipped: Vec<String>,
    /// The keys its version takes (from the catalogue when it was installed).
    #[serde(default)]
    pub hotkeys: Vec<String>,
}

#[derive(Serialize, Clone)]
pub struct Offer {
    #[serde(flatten)]
    pub entry: Entry,
    /// The newest build for the port being played.
    pub build: Build,
    /// The version installed in this port ("" when it is not).
    pub installed: String,
    /// A newer version than the installed one is in the catalogue.
    pub update: bool,
    /// Every version that can be installed here, newest first (the catalogue's and the ones kept
    /// downloaded), to go back to an older one.
    pub versions: Vec<String>,
    /// Why it cannot be installed now (another mod uses its loader...), "" when it can.
    pub blocked: String,
    /// Its keys that the port or an installed mod also use (a warning, never a block).
    pub clashes: Vec<HotkeyClash>,
}

#[derive(Serialize, Clone)]
pub struct PackView {
    #[serde(flatten)]
    pub pack: Pack,
    /// Its mods that this port cannot load (the pack installs the rest).
    pub missing: Vec<String>,
    /// How many of its mods are already in.
    pub installed: usize,
}

#[derive(Serialize)]
pub struct Shop {
    pub port_name: String,
    pub port_kind: String,
    pub offers: Vec<Offer>,
    pub packs: Vec<PackView>,
    /// Installed here but no longer in the catalogue (or not for this port): it can still be removed.
    pub orphans: Vec<Installed>,
    /// Why the catalogue could not be read ("" when it was).
    pub error: String,
}

/// One line of enhanced\tienda\historial.jsonl.
#[derive(Serialize, Deserialize, Clone)]
pub struct History {
    pub when: String,
    /// instalar | actualizar | volver | quitar
    pub action: String,
    pub id: String,
    pub name: String,
    pub version: String,
    /// The version it had before ("" when none).
    pub from: String,
    pub ok: bool,
    pub error: String,
}

fn client() -> Res<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .user_agent(concat!("Ocaso/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .connect_timeout(std::time::Duration::from_secs(20))
        // a whole download of up to 512 MiB on a slow connection
        .timeout(std::time::Duration::from_secs(3600))
        .build()
        .map_err(err("preparar la conexión"))
}

pub fn fetch_catalog() -> Res<Catalog> {
    let text = client()?
        .get(CATALOG_URL)
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("no se pudo leer la tienda de GitHub ({e})"))?
        .text()
        .map_err(err("leer la tienda"))?;
    parse_catalog(&text)
}

pub fn parse_catalog(text: &str) -> Res<Catalog> {
    let c: Catalog = serde_json::from_str(text).map_err(|e| format!("la tienda tiene un formato que esta versión de Ocaso no entiende ({e}): actualiza Ocaso"))?;
    if c.version != CATALOG_VERSION {
        return Err("la tienda es de una versión más nueva de Ocaso: actualízalo en «ajustes»".into());
    }
    Ok(c)
}

/// "0.10.2-alpha" < "0.10.2" < "0.10.10": numbers compared as numbers, a suffix makes it earlier.
pub fn cmp_version(a: &str, b: &str) -> std::cmp::Ordering {
    let split = |s: &str| -> (Vec<u64>, String) {
        let s = s.trim().trim_start_matches(['v', 'V']);
        let (core, pre) = match s.find(['-', '+']) {
            Some(i) => (&s[..i], s[i + 1..].to_string()),
            None => (s, String::new()),
        };
        (core.split('.').map(|x| x.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0)).collect(), pre)
    };
    let (na, pa) = split(a);
    let (nb, pb) = split(b);
    for i in 0..na.len().max(nb.len()) {
        let (x, y) = (na.get(i).copied().unwrap_or(0), nb.get(i).copied().unwrap_or(0));
        if x != y {
            return x.cmp(&y);
        }
    }
    match (pa.is_empty(), pb.is_empty()) {
        (true, false) => std::cmp::Ordering::Greater,
        (false, true) => std::cmp::Ordering::Less,
        _ => pa.cmp(&pb),
    }
}

/// The build of `e` for this port: the version asked for, else the newest.
pub fn pick_build(e: &Entry, kind: &str, want: Option<&str>) -> Option<Build> {
    let mut v: Vec<&Build> = e.builds.iter().filter(|b| b.ports.iter().any(|p| p == kind)).collect();
    if let Some(w) = want {
        return v.into_iter().find(|b| b.version == w).cloned();
    }
    v.sort_by(|a, b| cmp_version(&b.version, &a.version));
    v.first().map(|b| (*b).clone())
}

/// Pictures are only taken from GitHub: the mod's own repository, or images in its README.
pub fn image_allowed(page: &str, url: &str) -> bool {
    let repo = page.trim_end_matches('/').trim_start_matches("https://github.com/");
    url.starts_with(&format!("https://raw.githubusercontent.com/{repo}/"))
        || url.starts_with(&format!("https://github.com/{repo}/raw/"))
        || url.starts_with("https://github.com/user-attachments/assets/")
        || url.starts_with("https://user-images.githubusercontent.com/")
}

/// The rules every entry meets before anything is downloaded.
fn check_entry(e: &Entry, b: &Build) -> Res<()> {
    let id_ok = !e.id.is_empty() && e.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !id_ok {
        return Err(format!("{}: identificador no válido", e.name));
    }
    let repo = e.page.trim_end_matches('/');
    if !repo.starts_with("https://github.com/") || repo.matches('/').count() != 4 {
        return Err(format!("{}: su página no es un repositorio de GitHub", e.name));
    }
    if !b.url.starts_with(&format!("{repo}/releases/download/")) {
        return Err(format!("{}: el archivo no es una versión publicada en su propio GitHub, no lo descargo", e.name));
    }
    if b.sha256.len() != 64 || !b.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("{}: la tienda no trae su SHA-256", e.name));
    }
    if b.library.is_empty() && b.beside_exe.is_empty() {
        return Err(format!("{}: la tienda no dice dónde van sus archivos", e.name));
    }
    if e.requires.iter().any(|r| r.split('|').any(|a| a == e.id || a.is_empty())) {
        return Err(format!("{}: dependencias no válidas", e.name));
    }
    if !e.loader.is_empty() && (e.loader.contains(['/', '\\']) || e.loader.contains("..")) {
        return Err(format!("{}: cargador no válido", e.name));
    }
    if e.conflicts.iter().any(|c| c == &e.id || c.is_empty()) {
        return Err(format!("{}: incompatibilidades no válidas", e.name));
    }
    if b.version.is_empty() || b.version.contains(['/', '\\', ':']) {
        return Err(format!("{}: versión no válida", e.name));
    }
    let keys = e.hotkeys.iter().chain(&b.hotkeys);
    if e.hotkeys.len() > MAX_HOTKEYS || b.hotkeys.len() > MAX_HOTKEYS || keys.clone().any(|k| normalize_hotkey(k).is_none()) {
        return Err(format!("{}: teclas no válidas", e.name));
    }
    Ok(())
}

fn port_kind(paths: &Paths) -> &'static str {
    if paths.vodka { "vodka" } else { "larpcity" }
}

/// Where a port loads files "beside the exe" from: bin\ (LarpCity) or beside vodka.exe.
pub fn exe_dir(paths: &Paths) -> PathBuf {
    if paths.vodka { paths.root.clone() } else { paths.root.join("bin") }
}

fn store_dir(paths: &Paths) -> PathBuf {
    paths.enhanced().join("tienda")
}

pub fn installed(paths: &Paths) -> Vec<Installed> {
    let mut v: Vec<Installed> = fs::read_dir(store_dir(paths))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| fs::read_to_string(e.path()).ok())
        .filter_map(|s| serde_json::from_str(&s).ok())
        .collect();
    v.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    v
}

fn save_installed(paths: &Paths, i: &Installed) -> Res<()> {
    fs::create_dir_all(store_dir(paths)).map_err(err("crear la carpeta de la tienda"))?;
    crate::util::write_atomic(&store_dir(paths).join(format!("{}.json", i.id)), serde_json::to_string_pretty(i).unwrap().as_bytes()).map_err(|e| format!("guardar lo instalado: {e}"))
}

/// Library mods the store made for trainers: never enabled in co-op.
pub fn trainer_library_ids(paths: &Paths) -> Vec<String> {
    installed(paths).into_iter().filter(|i| i.trainer && !i.library_id.is_empty()).map(|i| i.library_id).collect()
}

/// A trainer that loads from beside the exe (it would load in co-op too), by name.
pub fn trainer_beside_exe(paths: &Paths) -> Option<String> {
    installed(paths).into_iter().find(|i| i.trainer && i.library_id.is_empty() && !i.placed.is_empty()).map(|i| i.name)
}

/// A store mod installed here that `e` cannot be installed with (either one says so).
fn conflict_with<'a>(e: &Entry, mine: &'a [Installed]) -> Option<&'a Installed> {
    mine.iter().find(|i| i.id != e.id && (e.conflicts.contains(&i.id) || i.conflicts.contains(&e.id)))
}

fn blocked(paths: &Paths, e: &Entry, mine: &[Installed]) -> String {
    if let Some(o) = conflict_with(e, mine) {
        return format!("no funciona junto a {}: quita {} para instalar este", o.name, o.name);
    }
    for r in &e.requires {
        if !r.split('|').any(|alt| mine.iter().any(|i| i.id == alt)) {
            return format!("necesita {} instalado: instálalo antes desde esta misma tienda", r.replace('|', " o "));
        }
    }
    if e.loader.is_empty() {
        return String::new();
    }
    if let Some(o) = mine.iter().find(|i| i.id != e.id && i.loader.eq_ignore_ascii_case(&e.loader)) {
        return format!("usa el mismo cargador ({}) que {}: quita {} para instalar este", e.loader, o.name, o.name);
    }
    let ours = mine.iter().any(|i| i.id == e.id);
    if !ours && exe_dir(paths).join(&e.loader).exists() {
        return format!("ya hay un {} de otro mod junto al juego ({}): quítalo antes para no pisarlo", e.loader, exe_dir(paths).display());
    }
    String::new()
}

/// The store for the port being played: only what it can load.
pub fn shop(paths: &Paths, port_name: &str, catalog: Res<Catalog>) -> Shop {
    let kind = port_kind(paths);
    let mine = installed(paths);
    let keyed: Vec<ModKeys> = {
        let entries = catalog.as_ref().map(|c| c.mods.as_slice()).unwrap_or(&[]);
        mine.iter().map(|i| mod_keys(paths, i, entries.iter().find(|e| e.id == i.id))).collect()
    };
    let mut s = Shop { port_name: port_name.to_string(), port_kind: kind.to_string(), offers: vec![], packs: vec![], orphans: vec![], error: String::new() };
    match catalog {
        Ok(c) => {
            for mut e in c.mods {
                let Some(b) = pick_build(&e, kind, None) else { continue };
                if check_entry(&e, &b).is_err() || e.builds.iter().filter(|x| x.ports.iter().any(|p| p == kind)).any(|x| check_entry(&e, x).is_err()) {
                    continue;
                }
                let page = e.page.clone();
                e.images.retain(|u| image_allowed(&page, u));
                if !CATEGORIES.contains(&e.category.as_str()) {
                    e.category = "tools".into();
                }
                let installed = mine.iter().find(|i| i.id == e.id).map(|i| i.version.clone()).unwrap_or_default();
                let update = !installed.is_empty() && cmp_version(&b.version, &installed) == std::cmp::Ordering::Greater;
                let mut versions: Vec<String> = e.builds.iter().filter(|x| x.ports.iter().any(|p| p == kind)).map(|x| x.version.clone()).collect();
                for (v, _) in cached(paths, &e.id) {
                    if !versions.contains(&v) {
                        versions.push(v);
                    }
                }
                versions.sort_by(|a, b| cmp_version(b, a));
                let blocked = blocked(paths, &e, &mine);
                let keys = keyed.iter().find(|k| k.id == e.id).map(|k| k.keys.clone()).unwrap_or_else(|| effective_hotkeys(&e, &b));
                let clashes = clashes_for(kind, &e.id, &keys, &e.requires, &keyed);
                s.offers.push(Offer { entry: e, build: b, installed, update, versions, blocked, clashes });
            }
            for p in c.packs {
                let missing: Vec<String> = p.mods.iter().filter(|m| !s.offers.iter().any(|o| &o.entry.id == *m)).cloned().collect();
                if missing.len() == p.mods.len() {
                    continue;
                }
                let installed = p.mods.iter().filter(|m| mine.iter().any(|i| &i.id == *m)).count();
                s.packs.push(PackView { pack: p, missing, installed });
            }
            s.orphans = mine.into_iter().filter(|i| !s.offers.iter().any(|o| o.entry.id == i.id)).collect();
        }
        Err(e) => {
            s.error = e;
            s.orphans = mine;
        }
    }
    s
}

/// What installing `ids` takes, in order: the store mods they need that are not in yet come first.
/// Refused when one is not for this port, two of them (or one and an installed mod) cannot be
/// together, or two use the same loader. The player sees the list and says yes before anything.
pub fn plan(all: &[Entry], kind: &str, mine: &[Installed], ids: &[String]) -> Res<Vec<String>> {
    fn visit(id: &str, all: &[Entry], kind: &str, mine: &[Installed], out: &mut Vec<String>, stack: &mut Vec<String>) -> Res<()> {
        if out.iter().any(|x| x == id) || (mine.iter().any(|i| i.id == id) && !stack.is_empty()) {
            return Ok(());
        }
        if stack.iter().any(|x| x == id) {
            return Err(format!("la tienda tiene una dependencia circular en {id}"));
        }
        let e = all.iter().find(|e| e.id == id).ok_or_else(|| format!("{id} no está en la tienda"))?;
        pick_build(e, kind, None).ok_or_else(|| format!("{} no funciona con este port", e.name))?;
        stack.push(id.to_string());
        for r in &e.requires {
            let alts: Vec<&str> = r.split('|').collect();
            if alts.iter().any(|a| out.iter().any(|x| x == a) || mine.iter().any(|i| i.id == *a)) {
                continue;
            }
            // none in yet: the first one listed that this port can load, preferring one that can
            // sit beside what is installed and what this plan already brings (VISE + ViceHook, not Kerosene)
            let loads: Vec<&Entry> = alts.iter().filter_map(|a| all.iter().find(|x| x.id == *a && pick_build(x, kind, None).is_some())).collect();
            let near: Vec<&Entry> = out.iter().chain(stack.iter()).filter_map(|id| all.iter().find(|x| &x.id == id)).collect();
            let clash = |x: &Entry| {
                mine.iter().any(|i| x.conflicts.contains(&i.id) || i.conflicts.contains(&x.id) || (!x.loader.is_empty() && x.loader.eq_ignore_ascii_case(&i.loader)))
                    || near.iter().any(|o| x.conflicts.contains(&o.id) || o.conflicts.contains(&x.id) || (!x.loader.is_empty() && x.loader.eq_ignore_ascii_case(&o.loader)))
            };
            let pick = loads.iter().find(|x| !clash(x)).or(loads.first()).map(|x| x.id.as_str()).ok_or_else(|| format!("{} necesita {}, que no funciona con este port", e.name, r.replace('|', " o ")))?;
            visit(pick, all, kind, mine, out, stack)?;
        }
        stack.pop();
        if !mine.iter().any(|i| i.id == id) || stack.is_empty() {
            out.push(id.to_string());
        }
        Ok(())
    }
    let mut out = vec![];
    for id in ids {
        visit(id, all, kind, mine, &mut out, &mut vec![])?;
    }
    for (n, id) in out.iter().enumerate() {
        let e = all.iter().find(|e| &e.id == id).unwrap();
        if let Some(o) = conflict_with(e, mine) {
            return Err(format!("{} no funciona junto a {}, que tienes instalado", e.name, o.name));
        }
        for other in out.iter().skip(n + 1) {
            let f = all.iter().find(|x| &x.id == other).unwrap();
            if e.conflicts.contains(other) || f.conflicts.contains(id) {
                return Err(format!("{} y {} no funcionan juntos", e.name, f.name));
            }
            if !e.loader.is_empty() && e.loader.eq_ignore_ascii_case(&f.loader) {
                return Err(format!("{} y {} usan el mismo cargador ({}): solo puede haber uno", e.name, f.name, e.loader));
            }
        }
        if !e.loader.is_empty() {
            if let Some(o) = mine.iter().find(|i| &i.id != id && i.loader.eq_ignore_ascii_case(&e.loader)) {
                return Err(format!("{} usa el mismo cargador ({}) que {}, que tienes instalado", e.name, e.loader, o.name));
            }
        }
    }
    Ok(out)
}

// ---------- the keys mods take, and where they meet ----------

/// At most this many keys per mod or build in the catalogue.
const MAX_HOTKEYS: usize = 8;

/// The keys each port answers to in the game by itself (LarpCity 1.3 gameinput/mouse.rs and the
/// overlays; VODKA README «Overlays» and «Other shortcuts»).
pub const PORT_KEYS: &[(&str, &str, &str)] = &[
    ("larpcity", "F5", "controles a pie mientras conduces"),
    ("larpcity", "F6", "soltar o atrapar el ratón"),
    ("larpcity", "F7", "vista en primera persona"),
    ("larpcity", "F8", "centrado de la cámara del vehículo"),
    ("larpcity", "F9", "panel de rendimiento"),
    ("larpcity", "F10", "menú de ajustes"),
    ("vodka", "F5", "controles a pie mientras conduces"),
    ("vodka", "F6", "soltar o atrapar el ratón"),
    ("vodka", "F7", "vista en primera persona"),
    ("vodka", "F8", "centrado de la cámara del vehículo"),
    ("vodka", "F9", "panel de rendimiento"),
    ("vodka", "F10", "menú de ajustes"),
    ("vodka", "F11", "descartar los avisos de rendimiento (desde VODKA 0.7.6)"),
];

/// SumoNoir Achievements: its list key lives in `<data>\achievements\config.ini` (key = F11 by
/// default, README «Settings»), one per profile because it follows LARP_DATA_DIR.
pub const ACHIEVEMENTS_ID: &str = "larp-achievements";

fn key_part(part: &str) -> Option<String> {
    let low = part.trim().to_lowercase();
    let named = match low.as_str() {
        "ctrl" | "control" => "Ctrl",
        "shift" | "mayús" | "mayus" => "Shift",
        "alt" => "Alt",
        "insert" | "ins" | "insertar" => "Insert",
        "delete" | "del" | "supr" => "Delete",
        "home" | "inicio" => "Home",
        "end" | "fin" => "End",
        "pgup" | "pageup" | "repág" | "repag" => "PgUp",
        "pgdn" | "pagedown" | "avpág" | "avpag" => "PgDn",
        "up" | "arriba" => "Up",
        "down" | "abajo" => "Down",
        "left" | "izquierda" => "Left",
        "right" | "derecha" => "Right",
        "space" | "espacio" => "Space",
        "tab" => "Tab",
        "enter" | "intro" | "return" => "Enter",
        "esc" | "escape" => "Esc",
        "backspace" => "Backspace",
        "pause" | "pausa" => "Pause",
        "scrolllock" => "ScrollLock",
        "printscreen" | "impr" => "PrintScreen",
        "capslock" => "CapsLock",
        "numlock" => "NumLock",
        "menu" => "Menu",
        _ => "",
    };
    if !named.is_empty() {
        return Some(named.into());
    }
    if let Some(n) = low.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
        return (1..=24).contains(&n).then(|| format!("F{n}"));
    }
    if let Some(n) = low.strip_prefix("num").and_then(|n| n.parse::<u8>().ok()) {
        return (n <= 9).then(|| format!("Num{n}"));
    }
    let mut chars = low.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_alphanumeric() => Some(c.to_ascii_uppercase().to_string()),
        (Some(c), None) if ";=,-./`[\\]'".contains(c) => Some(c.to_string()),
        _ => None,
    }
}

/// "ctrl + shift + o" to "Ctrl+Shift+O": up to three keys, modifiers first (Ctrl, Shift, Alt) and
/// one other key last. None for a name it does not know, a repeated key or modifiers alone.
pub fn normalize_hotkey(s: &str) -> Option<String> {
    let parts: Vec<String> = s.split('+').map(key_part).collect::<Option<Vec<_>>>()?;
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    let is_mod = |p: &String| matches!(p.as_str(), "Ctrl" | "Shift" | "Alt");
    let keys: Vec<&String> = parts.iter().filter(|p| !is_mod(p)).collect();
    if keys.len() != 1 {
        return None;
    }
    let mut out: Vec<&str> = vec![];
    for m in ["Ctrl", "Shift", "Alt"] {
        match parts.iter().filter(|p| p.as_str() == m).count() {
            0 => {}
            1 => out.push(m),
            _ => return None,
        }
    }
    out.push(keys[0]);
    Some(out.join("+"))
}

/// The keys a build takes: its own list, else the mod's.
pub fn effective_hotkeys(e: &Entry, b: &Build) -> Vec<String> {
    let v = if b.hotkeys.is_empty() { &e.hotkeys } else { &b.hotkeys };
    v.iter().filter_map(|k| normalize_hotkey(k)).collect()
}

/// An installed mod and the keys it takes now.
#[derive(Serialize, Clone, Debug, Default)]
pub struct ModKeys {
    pub id: String,
    pub name: String,
    pub keys: Vec<String>,
    #[serde(skip)]
    pub requires: Vec<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct HotkeyClash {
    pub key: String,
    /// The mod looked at.
    pub name: String,
    /// The port ("VODKA", "LarpCity") or the other mod that also uses the key.
    pub with: String,
    /// What the port does with it ("" for a mod).
    pub what: String,
    pub port: bool,
}

fn port_title(kind: &str) -> &'static str {
    if kind == "vodka" { "VODKA" } else { "LarpCity" }
}

/// The data folders of a port's profiles that exist (historia first).
fn data_dirs(paths: &Paths) -> Vec<PathBuf> {
    [Profile::Main, Profile::Sandbox, Profile::Coop].into_iter().map(|p| paths.data_dir(p)).filter(|d| d.is_dir()).collect()
}

/// The `key = ...` value of an ini text, normalised.
pub fn ini_key(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let l = l.split([';', '#']).next().unwrap_or("").trim();
        let (k, v) = l.split_once('=')?;
        (k.trim().eq_ignore_ascii_case(name)).then(|| normalize_hotkey(v.trim())).flatten()
    })
}

/// The list key SumoNoir Achievements reads in historia, when its config.ini says one.
fn achievements_key(paths: &Paths) -> Option<String> {
    let f = paths.data_dir(Profile::Main).join("achievements").join("config.ini");
    ini_key(&crate::ini::read_text(&f).ok()?, "key")
}

/// The keys an installed mod takes now: what its config says when Ocaso knows where (SumoNoir
/// Achievements), else what the catalogue said when it was installed, else the catalogue's now.
pub fn mod_keys(paths: &Paths, i: &Installed, entry: Option<&Entry>) -> ModKeys {
    let mut keys = i.hotkeys.clone();
    if keys.is_empty() {
        if let Some(e) = entry {
            if let Some(b) = e.builds.iter().find(|b| b.version == i.version).cloned().or_else(|| pick_build(e, port_kind(paths), None)) {
                keys = effective_hotkeys(e, &b);
            }
        }
    }
    if i.id == ACHIEVEMENTS_ID {
        if let Some(k) = achievements_key(paths) {
            keys = vec![k];
        }
    }
    ModKeys { id: i.id.clone(), name: i.name.clone(), keys, requires: i.requires.clone() }
}

fn related(a_id: &str, a_req: &[String], b_id: &str, b_req: &[String]) -> bool {
    a_req.iter().any(|r| r.split('|').any(|x| x == b_id)) || b_req.iter().any(|r| r.split('|').any(|x| x == a_id))
}

/// The keys of mod `id` that the port or another of `others` also take. A mod and one it needs are
/// made to work together (a Kerosene addon in Kerosene's menu): they never count.
pub fn clashes_for(kind: &str, id: &str, keys: &[String], requires: &[String], others: &[ModKeys]) -> Vec<HotkeyClash> {
    let name = others.iter().find(|o| o.id == id).map(|o| o.name.clone()).unwrap_or_else(|| id.to_string());
    let mut v = vec![];
    for k in keys {
        for (_, pk, what) in PORT_KEYS.iter().filter(|(kd, pk, _)| *kd == kind && pk == k) {
            v.push(HotkeyClash { key: pk.to_string(), name: name.clone(), with: port_title(kind).into(), what: what.to_string(), port: true });
        }
        for o in others.iter().filter(|o| o.id != id && !related(id, requires, &o.id, &o.requires)) {
            if o.keys.iter().any(|ok| ok == k) {
                v.push(HotkeyClash { key: k.clone(), name: name.clone(), with: o.name.clone(), what: String::new(), port: false });
            }
        }
    }
    v
}

/// One sentence for the player after an install: "Ojo, teclas repetidas: F11 (VODKA), F4 (Kerosene)."
/// Only keys and names inside, so the English page can translate it with one pattern.
pub fn clash_sentence(cl: &[HotkeyClash], changeable: bool) -> String {
    let parts: Vec<String> = cl.iter().map(|c| format!("{} ({})", c.key, c.with)).collect();
    let mut s = format!("Ojo, teclas repetidas: {}.", parts.join(", "));
    if changeable {
        s.push_str(" Puedes cambiar la suya en «teclas de los mods».");
    }
    s
}

/// A key Ocaso can change for the player, in a file the mod documents.
#[derive(Serialize, Clone, Debug)]
pub struct KeyChange {
    pub id: String,
    pub name: String,
    pub current: String,
    /// A key nothing else here uses, to offer.
    pub suggested: String,
    /// The config.ini files it is changed in (historia first).
    pub files: Vec<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct HotkeyReport {
    pub port_kind: String,
    pub port_name: String,
    /// (key, what the port does with it).
    pub port_keys: Vec<(String, String)>,
    pub mods: Vec<ModKeys>,
    pub clashes: Vec<HotkeyClash>,
    pub achievements: Option<KeyChange>,
}

/// A single key the list cannot take, as SumoNoir Achievements itself refuses it (config.rs
/// `key_taken`: the list's own keys, the modifiers alone and F6 to F10, which larp takes).
fn achievements_refuses(key: &str) -> bool {
    matches!(key, "Backspace" | "Tab" | "Enter" | "Ctrl" | "Shift" | "Alt" | "Esc" | "PgUp" | "PgDn" | "Left" | "Up" | "Right" | "Down" | "F6" | "F7" | "F8" | "F9" | "F10")
}

fn files_for_achievements(paths: &Paths) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = data_dirs(paths).into_iter().map(|d| d.join("achievements")).filter(|d| d.is_dir()).map(|d| d.join("config.ini")).collect();
    if v.is_empty() {
        v.push(paths.data_dir(Profile::Main).join("achievements").join("config.ini"));
    }
    v
}

/// Every key in this port: the port's own, each installed mod's, and where two meet.
pub fn hotkey_report(paths: &Paths, port_name: &str, catalog: Option<&Catalog>) -> HotkeyReport {
    let kind = port_kind(paths);
    let mine = installed(paths);
    let entries = catalog.map(|c| c.mods.as_slice()).unwrap_or(&[]);
    let mods: Vec<ModKeys> = mine.iter().map(|i| mod_keys(paths, i, entries.iter().find(|e| e.id == i.id))).collect();
    let mut clashes = vec![];
    for (n, m) in mods.iter().enumerate() {
        // Each mod against the port, and against the mods after it (each pair once).
        let mut pool: Vec<ModKeys> = mods[n + 1..].to_vec();
        pool.push(m.clone());
        let found = clashes_for(kind, &m.id, &m.keys, &m.requires, &pool);
        let (port, other): (Vec<_>, Vec<_>) = found.into_iter().partition(|c| c.port);
        clashes.extend(port);
        clashes.extend(other);
    }
    let achievements = mods.iter().find(|m| m.id == ACHIEVEMENTS_ID).map(|m| {
        let current = m.keys.first().cloned().unwrap_or_else(|| "F11".into());
        let taken = |k: &str| PORT_KEYS.iter().any(|(kd, pk, _)| *kd == kind && *pk == k) || mods.iter().any(|o| o.id != m.id && o.keys.iter().any(|x| x == k));
        let suggested = ["F12", "Ctrl+F11", "Ctrl+Shift+F11", "Ctrl+Shift+L"].into_iter().find(|k| !taken(k) && *k != current).unwrap_or("Ctrl+Shift+L").to_string();
        KeyChange { id: m.id.clone(), name: m.name.clone(), current, suggested, files: files_for_achievements(paths).iter().map(|p| p.to_string_lossy().into_owned()).collect() }
    });
    HotkeyReport {
        port_kind: kind.into(),
        port_name: port_name.into(),
        port_keys: PORT_KEYS.iter().filter(|(kd, _, _)| *kd == kind).map(|(_, k, w)| (k.to_string(), w.to_string())).collect(),
        mods,
        clashes,
        achievements,
    }
}

/// `name = value` in an ini text: the first such line is replaced (its comment and line ending
/// kept out), or the line is added at the end. Nothing else changes.
pub fn set_ini_value(text: &str, name: &str, value: &str) -> String {
    let crlf = text.contains("\r\n");
    let nl = if crlf { "\r\n" } else { "\n" };
    let mut done = false;
    let mut out: Vec<String> = vec![];
    for line in text.split('\n') {
        let (body, cr) = match line.strip_suffix('\r') { Some(b) => (b, "\r"), None => (line, "") };
        let code = body.split([';', '#']).next().unwrap_or("");
        let is_it = code.split_once('=').is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(name));
        if is_it && !done {
            out.push(format!("{name} = {value}{cr}"));
            done = true;
        } else {
            out.push(format!("{body}{cr}"));
        }
    }
    let mut s = out.join("\n");
    if !done {
        if !s.is_empty() && !s.ends_with('\n') {
            s.push_str(nl);
        }
        s.push_str(&format!("{name} = {value}{nl}"));
    }
    s
}

/// Changes SumoNoir Achievements' list key in every profile's config.ini (a copy of each first, in
/// enhanced\backups\config). Refused for a key the mod itself refuses or the port uses.
pub fn set_achievements_key(paths: &Paths, key: &str) -> Res<String> {
    crate::util::ensure_no_port_running("cambiar la tecla de un mod")?;
    if !installed(paths).iter().any(|i| i.id == ACHIEVEMENTS_ID) {
        return Err("SumoNoir Achievements no está instalado en este port".into());
    }
    let key = normalize_hotkey(key).ok_or("esa tecla no la conozco: usa una como F12 o Ctrl+Mayús+L")?;
    if achievements_refuses(&key) {
        return Err(format!("{key} sola no vale: el mod la reserva para su lista o para el port (F6 a F10). Usa otra, o combínala con Ctrl, Mayús o Alt"));
    }
    let kind = port_kind(paths);
    if let Some((_, _, what)) = PORT_KEYS.iter().find(|(kd, pk, _)| *kd == kind && *pk == key) {
        return Err(format!("{key} ya la usa {} ({what}): elige otra", port_title(kind)));
    }
    let files = files_for_achievements(paths);
    for f in &files {
        let text = crate::ini::read_text(f).unwrap_or_default();
        if f.is_file() {
            crate::util::backup_file(paths, f, "logros")?;
        } else if let Some(dir) = f.parent() {
            fs::create_dir_all(dir).map_err(err("crear la carpeta del mod"))?;
        }
        crate::util::write_atomic(f, set_ini_value(&text, "key", &key).as_bytes())?;
    }
    Ok(format!("La lista de SumoNoir Achievements se abre ahora con {key}."))
}

#[tauri::command]
pub async fn shop_hotkeys(state: tauri::State<'_, crate::AppState>) -> Res<HotkeyReport> {
    let p = crate::paths(&state)?;
    let name = crate::active_port_name(&state);
    crate::blocking(move || Ok(hotkey_report(&p, &name, fetch_catalog().ok().as_ref()))).await
}

/// Changes a mod's key where Ocaso knows its file (only SumoNoir Achievements for now).
#[tauri::command]
pub async fn shop_set_mod_key(state: tauri::State<'_, crate::AppState>, id: String, key: String) -> Res<String> {
    let p = crate::paths(&state)?;
    crate::blocking(move || {
        if id != ACHIEVEMENTS_ID {
            return Err("Ocaso no sabe cambiar la tecla de ese mod: mira su página".into());
        }
        set_achievements_key(&p, &key)
    })
    .await
}

// ---------- the versions kept downloaded, and the history ----------

fn cache_dir(paths: &Paths) -> PathBuf {
    store_dir(paths).join("descargas")
}

fn cache_key(id: &str, version: &str) -> String {
    let v: String = version.chars().map(|c| if c.is_ascii_alphanumeric() || ".-_+".contains(c) { c } else { '_' }).collect();
    format!("{id}@{v}")
}

#[derive(Serialize, Deserialize)]
struct Cached {
    entry: Entry,
    build: Build,
}

/// The versions of `id` kept downloaded here: (version, what the catalogue said of it).
fn cached(paths: &Paths, id: &str) -> Vec<(String, Cached)> {
    let mut v = vec![];
    for f in fs::read_dir(cache_dir(paths)).into_iter().flatten().flatten() {
        let n = f.file_name().to_string_lossy().to_string();
        if !n.starts_with(&format!("{id}@")) || !n.ends_with(".json") {
            continue;
        }
        if let Some(c) = fs::read_to_string(f.path()).ok().and_then(|s| serde_json::from_str::<Cached>(&s).ok()) {
            if c.entry.id == id && f.path().with_extension("bin").is_file() {
                v.push((c.build.version.clone(), c));
            }
        }
    }
    v.sort_by(|a, b| cmp_version(&b.0, &a.0));
    v
}

fn keep_download(paths: &Paths, e: &Entry, b: &Build, archive: &Path) {
    let dir = cache_dir(paths);
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let key = cache_key(&e.id, &b.version);
    if fs::copy(archive, dir.join(format!("{key}.bin"))).is_ok() {
        let _ = fs::write(dir.join(format!("{key}.json")), serde_json::to_vec_pretty(&Cached { entry: e.clone(), build: b.clone() }).unwrap());
    }
    for (v, _) in cached(paths, &e.id).into_iter().skip(KEEP_VERSIONS) {
        let k = cache_key(&e.id, &v);
        let _ = fs::remove_file(dir.join(format!("{k}.bin")));
        let _ = fs::remove_file(dir.join(format!("{k}.json")));
    }
}

fn record(paths: &Paths, h: History) {
    let _ = fs::create_dir_all(store_dir(paths));
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(store_dir(paths).join("historial.jsonl")) {
        let _ = writeln!(f, "{}", serde_json::to_string(&h).unwrap());
    }
}

/// What the store did in this port, newest first.
pub fn history(paths: &Paths) -> Vec<History> {
    let text = fs::read_to_string(store_dir(paths).join("historial.jsonl")).unwrap_or_default();
    let mut v: Vec<History> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    v.reverse();
    v.truncate(200);
    v
}

fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M").to_string()
}

fn sha256_of(p: &Path) -> Option<String> {
    let mut f = File::open(p).ok()?;
    let mut h = Sha256::new();
    std::io::copy(&mut f, &mut h).ok()?;
    Some(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn files_under(base: &Path, dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            files_under(base, &p, out);
        } else if let Ok(r) = p.strip_prefix(base) {
            out.push(r.to_path_buf());
        }
    }
}

/// A picture of a mod, as a data: URL. Only from GitHub (see image_allowed), at most 6 MB, kept in
/// `cache` so it is downloaded once.
pub fn image(cache: &Path, page: &str, url: &str) -> Res<String> {
    use base64::Engine;
    if !image_allowed(page, url) {
        return Err("esa imagen no es del GitHub del mod".into());
    }
    let key: String = Sha256::digest(url.as_bytes()).iter().take(12).map(|b| format!("{b:02x}")).collect();
    let file = cache.join(&key);
    let (bytes, mime) = match (fs::read(&file), fs::read_to_string(file.with_extension("tipo"))) {
        (Ok(b), Ok(m)) => (b, m),
        _ => {
            let c = reqwest::blocking::Client::builder()
                .user_agent(concat!("Ocaso/", env!("CARGO_PKG_VERSION")))
                .https_only(true)
                .timeout(std::time::Duration::from_secs(30))
                .redirect(reqwest::redirect::Policy::custom(|a| {
                    let ok = a.url().host_str().is_some_and(|h| h == "github.com" || h.ends_with(".githubusercontent.com"));
                    if ok && a.previous().len() < 5 { a.follow() } else { a.stop() }
                }))
                .build()
                .map_err(err("preparar la conexión"))?;
            let r = c.get(url).send().and_then(|r| r.error_for_status()).map_err(err("bajar la imagen"))?;
            let mime = r.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").split(';').next().unwrap_or("").trim().to_string();
            if !["image/png", "image/jpeg", "image/gif", "image/webp"].contains(&mime.as_str()) {
                return Err("no es una imagen".into());
            }
            if r.content_length().unwrap_or(0) > MAX_IMAGE {
                return Err("imagen demasiado grande".into());
            }
            let b = r.bytes().map_err(err("bajar la imagen"))?;
            if b.len() as u64 > MAX_IMAGE {
                return Err("imagen demasiado grande".into());
            }
            let _ = fs::create_dir_all(cache);
            let _ = fs::write(&file, &b);
            let _ = fs::write(file.with_extension("tipo"), &mime);
            (b.to_vec(), mime)
        }
    };
    Ok(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

fn download(url: &str, dest: &Path, want: &str, progress: &impl Fn(u64, u64, &str), what: &str) -> Res<()> {
    let mut resp = client()?.get(url).send().and_then(|r| r.error_for_status()).map_err(err("descargar"))?;
    let total = resp.content_length().unwrap_or(0);
    if total > MAX_DOWNLOAD {
        return Err(format!("{what}: el archivo es demasiado grande, no lo descargo"));
    }
    let mut f = File::create(dest).map_err(err("guardar la descarga"))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut done = 0u64;
    loop {
        let n = resp.read(&mut buf).map_err(err("descargar"))?;
        if n == 0 {
            break;
        }
        done += n as u64;
        if done > MAX_DOWNLOAD {
            return Err(format!("{what}: el archivo es demasiado grande, descarga descartada"));
        }
        f.write_all(&buf[..n]).map_err(err("guardar la descarga"))?;
        h.update(&buf[..n]);
        progress(done, total, what);
    }
    let got: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if !got.eq_ignore_ascii_case(want) {
        return Err(format!("{what}: el SHA-256 no coincide con el de la tienda, descarga descartada"));
    }
    Ok(())
}

/// A zip entry's path, or None when it would leave the folder it goes into.
fn safe_rel(name: &str) -> Option<PathBuf> {
    let p = Path::new(name);
    if name.contains(':') || p.is_absolute() || p.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
        return None;
    }
    Some(p.to_path_buf())
}

fn under(name: &str, item: &str) -> bool {
    if let Some(dir) = item.strip_suffix('/') {
        name.starts_with(&format!("{dir}/"))
    } else {
        name == item
    }
}

/// Installs (or updates to) the catalogue's build of `e` for this port. Returns a line for the player.
#[cfg(test)]
pub fn install(paths: &Paths, e: &Entry, progress: impl Fn(u64, u64, &str)) -> Res<String> {
    install_version(paths, e, None, progress)
}

/// Installs version `want` of `e` (None: the newest for this port). An older version comes from
/// the catalogue or from the copies kept downloaded. Every try goes into the history.
pub fn install_version(paths: &Paths, e: &Entry, want: Option<&str>, progress: impl Fn(u64, u64, &str)) -> Res<String> {
    crate::util::ensure_no_port_running("instalar un mod")?;
    crate::crash::restore(paths)?;
    let kind = port_kind(paths);
    let kept = want.and_then(|w| cached(paths, &e.id).into_iter().find(|(v, _)| v == w)).map(|(_, c)| c);
    let (e, b) = match pick_build(e, kind, want) {
        Some(b) => (e.clone(), b),
        None => match kept {
            // An old version no longer in the catalogue, from its kept download (it was checked then).
            Some(c) if c.build.ports.iter().any(|p| p == kind) => (Entry { builds: vec![c.build.clone()], ..c.entry.clone() }, c.build),
            _ => return Err(match want { Some(w) => format!("la versión {w} de {} ya no está disponible", e.name), None => format!("{} no es para este port", e.name) }),
        },
    };
    let e = &e;
    check_entry(e, &b)?;
    let mine = installed(paths);
    let old = mine.iter().find(|i| i.id == e.id).cloned();
    let from = old.as_ref().map(|o| o.version.clone()).unwrap_or_default();
    let action = match &old {
        None => "instalar",
        Some(o) if cmp_version(&b.version, &o.version) == std::cmp::Ordering::Less => "volver",
        Some(_) => "actualizar",
    };
    let result = (|| {
        let why = blocked(paths, e, &mine);
        if !why.is_empty() {
            return Err(why);
        }
        static RUN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = RUN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let stage = std::env::temp_dir().join(format!("ocaso-tienda-{}-{}-{}-{n}", e.id, std::process::id(), crate::util::stamp()));
        let _ = fs::remove_dir_all(&stage);
        fs::create_dir_all(&stage).map_err(err("crear una carpeta temporal"))?;
        let r = install_staged(paths, e, &b, old, &mine, &stage, &progress);
        let _ = fs::remove_dir_all(&stage);
        r
    })();
    record(paths, History { when: now(), action: action.into(), id: e.id.clone(), name: e.name.clone(), version: b.version.clone(), from, ok: result.is_ok(), error: result.as_ref().err().cloned().unwrap_or_default() });
    result
}

fn install_staged(paths: &Paths, e: &Entry, b: &Build, old: Option<Installed>, mine: &[Installed], stage: &Path, progress: &impl Fn(u64, u64, &str)) -> Res<String> {
    let archive = stage.join("descarga.zip");
    let kept = cache_dir(paths).join(format!("{}.bin", cache_key(&e.id, &b.version)));
    if sha256_of(&kept).is_some_and(|h| h.eq_ignore_ascii_case(&b.sha256)) {
        // Downloaded before and still the same bytes: no need for the internet.
        fs::copy(&kept, &archive).map_err(err("leer la copia guardada"))?;
    } else {
        download(&b.url, &archive, &b.sha256, progress, &format!("descargando {}", e.name))?;
    }
    progress(0, 0, &format!("instalando {}", e.name));
    // Everything comes out of the zip into the staging folder first: a bad entry stops it here.
    let lib_stage = stage.join("biblioteca");
    let beside_stage = stage.join("junto");
    let whole_zip = b.library == "." || b.library == "/";
    let lib_prefix = if b.library.is_empty() || whole_zip { String::new() } else { format!("{}/", b.library.trim_end_matches('/')) };
    let mut beside: Vec<String> = vec![];
    // Where an entry goes: (into the library?, its path there), or None when it is not used.
    let mut route = |name: &str| -> Res<Option<(bool, PathBuf)>> {
        // installer and updater scripts are never installed: Ocaso updates the mod itself
        if crate::mods::is_script(name) {
            return Ok(None);
        }
        let lib_wanted = b.library_only.is_empty() || b.library_only.iter().any(|it| under(name, it));
        let (lib, rel) = if lib_wanted && !lib_prefix.is_empty() && name.starts_with(&lib_prefix) {
            (true, name[lib_prefix.len()..].to_string())
        } else if b.beside_exe.iter().any(|it| under(name, it)) {
            let rel = format!("{}{}", b.beside_dir, name.strip_prefix(&b.beside_base).unwrap_or(name));
            beside.push(rel.clone());
            (false, rel)
        } else if whole_zip && lib_wanted {
            (true, name.to_string())
        } else {
            return Ok(None);
        };
        let p = safe_rel(&rel).ok_or_else(|| format!("{}: la descarga trae una ruta no válida ({name}), no la instalo", e.name))?;
        Ok(Some((lib, p)))
    };
    let write = |lib: bool, rel: &Path, r: &mut dyn Read| -> Res<()> {
        let out = if lib { lib_stage.join(rel) } else { beside_stage.join(rel) };
        fs::create_dir_all(out.parent().unwrap()).map_err(err("descomprimir"))?;
        let mut w = File::create(&out).map_err(err("descomprimir"))?;
        std::io::copy(r, &mut w).map_err(err("descomprimir"))?;
        Ok(())
    };
    let mut head = [0u8; 2];
    let is_zip = File::open(&archive).and_then(|mut f| f.read_exact(&mut head)).is_ok() && &head == b"PK";
    if is_zip {
        let mut z = zip::ZipArchive::new(File::open(&archive).map_err(err("abrir la descarga"))?).map_err(err("leer la descarga"))?;
        for i in 0..z.len() {
            let mut f = z.by_index(i).map_err(err("leer la descarga"))?;
            if f.is_dir() {
                continue;
            }
            let name = f.name().replace('\\', "/");
            if let Some((lib, rel)) = route(&name)? {
                write(lib, &rel, &mut f)?;
            }
        }
    } else {
        // A mod published as one file (a .luau script, an .asi): its name is the URL's last part.
        let name = b.url.rsplit('/').next().unwrap_or_default().to_string();
        if let Some((lib, rel)) = route(&name)? {
            write(lib, &rel, &mut File::open(&archive).map_err(err("abrir la descarga"))?)?;
        }
    }
    if (whole_zip || !lib_prefix.is_empty()) && !lib_stage.is_dir() {
        return Err(format!("{}: falta su carpeta {} en la descarga", e.name, b.library));
    }
    if !b.beside_exe.is_empty() && beside.is_empty() {
        return Err(format!("{}: faltan sus archivos en la descarga", e.name));
    }

    // 0. No mod may overwrite another one's file with different content: refused before touching
    //    anything, naming both (the same file with the same bytes, a shared library, is fine).
    let dir = exe_dir(paths);
    for o in mine.iter().filter(|o| o.id != e.id) {
        for rel in &beside {
            if b.keep.iter().any(|k| k.eq_ignore_ascii_case(rel)) {
                continue;
            }
            if o.placed.iter().any(|p| p.eq_ignore_ascii_case(rel)) && sha256_of(&dir.join(rel)) != sha256_of(&beside_stage.join(rel)) {
                return Err(format!("{} y {} traen un archivo distinto con el mismo nombre ({rel}): no pueden estar instalados a la vez", e.name, o.name));
            }
        }
        if !o.library_id.is_empty() && lib_stage.is_dir() {
            let theirs = crate::mods::library_dir(paths, &o.library_id);
            let mut ours = vec![];
            files_under(&lib_stage, &lib_stage, &mut ours);
            for rel in ours.iter().filter(|r| r.as_path() != Path::new("mod.json")) {
                let t = theirs.join(rel);
                if t.is_file() && sha256_of(&t) != sha256_of(&lib_stage.join(rel)) {
                    return Err(format!("{} y {} traen un archivo distinto con el mismo nombre ({}): no pueden estar instalados a la vez", e.name, o.name, rel.display()));
                }
            }
        }
    }

    // 1. The library mod. On an update, files the mod wrote while playing (its settings, saved
    //    outfits...) come along: whatever the old copy has that the old build did not ship and the
    //    new zip does not bring.
    let mut library_id = String::new();
    let mut shipped = vec![];
    if lib_stage.is_dir() {
        let mut rels = vec![];
        files_under(&lib_stage, &lib_stage, &mut rels);
        shipped = rels.iter().map(|r| r.to_string_lossy().replace('\\', "/")).collect();
        shipped.sort();
        if let Some(o) = old.as_ref().filter(|o| !o.library_id.is_empty()) {
            let old_dir = crate::mods::library_dir(paths, &o.library_id);
            carry_user_files(&old_dir, &old_dir, &lib_stage, &o.shipped);
        }
        let info = crate::mods::add(paths, vec![lib_stage.to_string_lossy().into_owned()], Some(e.name.clone()))?;
        library_id = info.id.clone();
        let src = format!("tienda: {} {}", e.page, b.version);
        let enable = || -> Res<()> {
            crate::mods::set_source(paths, &library_id, &src)?;
            // An update keeps where the player had it on or off; a new install goes into historia and sandbox.
            let before = old.as_ref().map(|o| o.library_id.clone()).filter(|id| !id.is_empty());
            for p in [crate::util::Profile::Main, crate::util::Profile::Sandbox, crate::util::Profile::Coop] {
                let on = match &before {
                    Some(id) => crate::mods::enabled_in(paths, id, p),
                    None => p != crate::util::Profile::Coop,
                };
                if on && !(e.trainer && p == crate::util::Profile::Coop) {
                    crate::mods::set_enabled(paths, &library_id, p, true)?;
                }
            }
            Ok(())
        };
        if let Err(x) = enable() {
            let _ = crate::mods::remove(paths, &library_id);
            return Err(x);
        }
    }

    // 2. Beside the exe. A file that is ours from the old version is replaced; anything else is
    //    backed up first; settings files in `keep` stay as they are.
    let dir = exe_dir(paths);
    let mut inst = Installed { id: e.id.clone(), name: e.name.clone(), version: b.version.clone(), trainer: e.trainer, loader: e.loader.clone(), library_id: library_id.clone(), placed: vec![], backups: old.as_ref().map(|o| o.backups.clone()).unwrap_or_default(), requires: e.requires.clone(), conflicts: e.conflicts.clone(), when: now(), shipped, hotkeys: effective_hotkeys(e, b) };
    let backup_root = paths.backups().join(format!("tienda-{}-{}", e.id, crate::util::stamp()));
    let prior = inst.backups.len();
    // For the undo: the files this run wrote, and the old version's files it replaced (copied first).
    let mut wrote: Vec<String> = vec![];
    let mut ours_before: Vec<(String, String)> = vec![];
    let placing = (|| -> Res<()> {
        for rel in &beside {
            let to = dir.join(rel);
            let was_ours = old.as_ref().is_some_and(|o| o.placed.iter().any(|p| p.eq_ignore_ascii_case(rel)));
            if to.exists() && b.keep.iter().any(|k| k.eq_ignore_ascii_case(rel)) {
                // The player's own settings: left alone, and still theirs if the mod goes.
                if was_ours {
                    inst.placed.push(rel.clone());
                }
                continue;
            }
            if to.exists() {
                let copy = if was_ours { stage.join("anterior").join(rel) } else { backup_root.join(rel) };
                fs::create_dir_all(copy.parent().unwrap()).map_err(err("hacer la copia de seguridad"))?;
                fs::copy(&to, &copy).map_err(err("hacer la copia de seguridad"))?;
                let pair = (rel.clone(), copy.to_string_lossy().into_owned());
                if was_ours { ours_before.push(pair) } else { inst.backups.push(pair) }
            }
            fs::create_dir_all(to.parent().unwrap()).map_err(err("crear la carpeta"))?;
            wrote.push(rel.clone());
            fs::copy(beside_stage.join(rel), &to).map_err(err("poner un archivo del mod"))?;
            inst.placed.push(rel.clone());
        }
        // An update that no longer ships a file of the old one: it goes (only files that were ours).
        if let Some(o) = old.as_ref() {
            for p in o.placed.iter().filter(|p| !inst.placed.iter().any(|q| q.eq_ignore_ascii_case(p))) {
                let _ = fs::remove_file(dir.join(p));
            }
        }
        Ok(())
    })();
    if let Err(x) = placing {
        // Undo: what this run wrote goes, what it replaced (another program's files and the old
        // version's) comes back, the new library mod goes: the old version stays as it was.
        let mut back = inst.backups[prior..].to_vec();
        back.extend(ours_before);
        undo_beside(&dir, &Installed { placed: wrote, backups: back, ..Default::default() });
        if !library_id.is_empty() {
            let _ = crate::mods::remove(paths, &library_id);
        }
        return Err(x);
    }
    if let Some(o) = old.as_ref().filter(|o| !o.library_id.is_empty() && o.library_id != library_id) {
        let _ = crate::mods::remove(paths, &o.library_id);
    }
    save_installed(paths, &inst)?;
    keep_download(paths, e, b, &archive);
    let mut line = match old {
        Some(o) if cmp_version(&b.version, &o.version) == std::cmp::Ordering::Less => format!("{} vuelve a la versión {} (tenías la {}).", e.name, b.version, o.version),
        Some(o) if o.version != b.version => format!("{} actualizado de {} a {}.", e.name, o.version, b.version),
        Some(_) => format!("{} reinstalado.", e.name),
        None => format!("{} {} instalado.", e.name, b.version),
    };
    if e.trainer {
        line.push_str(" Se carga en historia y sandbox, nunca en el online.");
    }
    if !e.how.is_empty() {
        line.push(' ');
        line.push_str(&e.how);
    }
    // Keys the port or another mod already use: told now, never a reason to refuse.
    let others: Vec<ModKeys> = installed(paths).iter().filter(|i| i.id != e.id).map(|i| mod_keys(paths, i, None)).collect();
    let mine = installed(paths).into_iter().find(|i| i.id == e.id).map(|i| mod_keys(paths, &i, Some(e)).keys).unwrap_or_default();
    let cl = clashes_for(port_kind(paths), &e.id, &mine, &e.requires, &others);
    if !cl.is_empty() {
        line.push(' ');
        line.push_str(&clash_sentence(&cl, e.id == ACHIEVEMENTS_ID));
    }
    Ok(line)
}

/// Copies into the new version what the old library copy has that the mod wrote itself: never a file
/// the old build shipped (`shipped`, empty for mods installed before Ocaso kept that list) nor a
/// .dll or .asi, so a file the new version renamed or dropped is not loaded beside its replacement.
fn carry_user_files(base: &Path, dir: &Path, into: &Path, shipped: &[String]) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for x in rd.flatten() {
        let p = x.path();
        let Ok(rel) = p.strip_prefix(base) else { continue };
        let key = rel.to_string_lossy().replace('\\', "/");
        let lower = key.to_ascii_lowercase();
        if p.is_dir() {
            carry_user_files(base, &p, into, shipped);
        } else if lower.ends_with(".dll") || lower.ends_with(".asi") || shipped.iter().any(|s| s.eq_ignore_ascii_case(&key)) {
            continue;
        } else if rel != Path::new("mod.json") && !into.join(rel).exists() {
            let to = into.join(rel);
            if let Some(parent) = to.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::copy(&p, &to);
        }
    }
}

fn undo_beside(dir: &Path, inst: &Installed) {
    for p in &inst.placed {
        let _ = fs::remove_file(dir.join(p));
    }
    for (rel, copy) in &inst.backups {
        let to = dir.join(rel);
        if let Some(parent) = to.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::copy(copy, &to);
    }
    remove_empty_parents(dir, &inst.placed);
}

fn remove_empty_parents(dir: &Path, rels: &[String]) {
    let mut parents: Vec<PathBuf> = rels.iter().filter_map(|r| Path::new(r).parent().map(|p| p.to_path_buf())).filter(|p| !p.as_os_str().is_empty()).collect();
    parents.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    for p in parents {
        let mut cur = Some(p.as_path());
        while let Some(c) = cur.filter(|c| !c.as_os_str().is_empty()) {
            if fs::remove_dir(dir.join(c)).is_err() {
                break;
            }
            cur = c.parent();
        }
    }
}

/// Takes a mod the store installed out of this port: its files beside the exe go, whatever they
/// replaced comes back, and its library mod is removed.
pub fn remove(paths: &Paths, id: &str) -> Res<String> {
    crate::util::ensure_no_port_running("quitar un mod")?;
    crate::crash::restore(paths)?;
    let (nm, ver) = installed(paths).into_iter().find(|i| i.id == id).map(|i| (i.name, i.version)).unwrap_or_else(|| (id.to_string(), String::new()));
    let r = remove_inner(paths, id);
    record(paths, History { when: now(), action: "quitar".into(), id: id.into(), name: nm, version: ver, from: String::new(), ok: r.is_ok(), error: r.as_ref().err().cloned().unwrap_or_default() });
    r
}

fn remove_inner(paths: &Paths, id: &str) -> Res<String> {
    let all = installed(paths);
    // needed by an installed mod, unless another of its alternatives is in too
    let needs = |o: &Installed| o.requires.iter().any(|r| r.split('|').any(|a| a == id) && !r.split('|').any(|a| a != id && all.iter().any(|i| i.id == a)));
    if let Some(d) = all.iter().find(|o| needs(o)) {
        return Err(format!("{} lo necesita: quita antes {}", d.name, d.name));
    }
    let i = all.into_iter().find(|i| i.id == id).ok_or("ese mod no está instalado desde la tienda")?;
    undo_beside(&exe_dir(paths), &i);
    if !i.library_id.is_empty() {
        crate::mods::remove(paths, &i.library_id)?;
    }
    fs::remove_file(store_dir(paths).join(format!("{}.json", i.id))).map_err(err("olvidar el mod"))?;
    Ok(if i.backups.is_empty() { format!("{} quitado.", i.name) } else { format!("{} quitado; lo que había antes ha vuelto a su sitio.", i.name) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog_file() -> Catalog {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("tienda").join("catalogo-3.json");
        parse_catalog(&fs::read_to_string(p).unwrap()).unwrap()
    }

    #[test]
    fn the_catalogue_in_the_repo_is_valid() {
        let c = catalog_file();
        assert!(!c.mods.is_empty());
        for e in &c.mods {
            assert!(!e.builds.is_empty(), "{}", e.id);
            for b in &e.builds {
                check_entry(e, b).unwrap();
                assert!(b.ports.iter().all(|p| p == "larpcity" || p == "vodka"), "{} {:?}", e.id, b.ports);
            }
        }
        let mut ids: Vec<_> = c.mods.iter().map(|e| &e.id).collect();
        ids.dedup();
        assert_eq!(ids.len(), c.mods.len());
    }

    #[test]
    fn the_catalogue_is_complete_for_the_store_page() {
        let c = catalog_file();
        for e in &c.mods {
            assert!(CATEGORIES.contains(&e.category.as_str()), "{}: categoría {}", e.id, e.category);
            assert!(!e.about_en.is_empty() && !e.about.is_empty(), "{}: descripción", e.id);
            for i in &e.images {
                assert!(image_allowed(&e.page, i), "{}: imagen {i}", e.id);
            }
            for b in &e.builds {
                assert!(b.date.len() == 10 && b.size > 0, "{} {}: fecha y tamaño", e.id, b.version);
            }
            for r in e.requires.iter().flat_map(|r| r.split('|')).chain(e.conflicts.iter().map(|s| s.as_str())) {
                assert!(c.mods.iter().any(|x| x.id == r), "{}: {r} no está en la tienda", e.id);
            }
        }
        for p in &c.packs {
            for m in &p.mods {
                assert!(c.mods.iter().any(|x| &x.id == m), "pack {}: {m}", p.id);
            }
            for kind in ["larpcity", "vodka"] {
                let ids: Vec<String> = p.mods.iter().filter(|m| c.mods.iter().any(|x| &x.id == *m && pick_build(x, kind, None).is_some())).cloned().collect();
                if !ids.is_empty() {
                    plan(&c.mods, kind, &[], &ids).unwrap_or_else(|e| panic!("pack {} en {kind}: {e}", p.id));
                }
            }
        }
    }

    #[test]
    fn versions_compare_as_numbers() {
        use std::cmp::Ordering::*;
        assert_eq!(cmp_version("0.10.2", "0.9.9"), Greater);
        assert_eq!(cmp_version("0.10.2-alpha", "0.10.2"), Less);
        assert_eq!(cmp_version("v1.1.0", "1.1"), Equal);
        assert_eq!(cmp_version("0.30.1", "0.26.3"), Greater);
    }

    fn entry(id: &str, requires: &[&str], conflicts: &[&str], loader: &str) -> Entry {
        Entry {
            id: id.into(),
            name: id.to_uppercase(),
            requires: requires.iter().map(|s| s.to_string()).collect(),
            conflicts: conflicts.iter().map(|s| s.to_string()).collect(),
            loader: loader.into(),
            builds: vec![Build { ports: vec!["larpcity".into()], version: "1.0".into(), ..Default::default() }],
            ..Default::default()
        }
    }

    #[test]
    fn plan_puts_dependencies_first_and_refuses_conflicts() {
        let all = vec![
            entry("kerosene", &[], &[], "xinput1_4.dll"),
            entry("vise", &[], &[], "xinput1_4.dll"),
            entry("radio", &["kerosene"], &[], ""),
            entry("cam", &["radio"], &[], ""),
            entry("other", &[], &["cam"], ""),
        ];
        assert_eq!(plan(&all, "larpcity", &[], &["cam".into()]).unwrap(), ["kerosene", "radio", "cam"]);
        let mine = vec![Installed { id: "kerosene".into(), name: "Kerosene".into(), loader: "xinput1_4.dll".into(), ..Default::default() }];
        assert_eq!(plan(&all, "larpcity", &mine, &["cam".into()]).unwrap(), ["radio", "cam"]);
        assert!(plan(&all, "larpcity", &mine, &["vise".into()]).unwrap_err().contains("cargador"));
        assert!(plan(&all, "larpcity", &[], &["kerosene".into(), "vise".into()]).unwrap_err().contains("cargador"));
        assert!(plan(&all, "larpcity", &[], &["cam".into(), "other".into()]).unwrap_err().contains("no funcionan juntos"));
        assert!(plan(&all, "vodka", &[], &["cam".into()]).unwrap_err().contains("port"));
        let mut cyc = all.clone();
        cyc[2].requires.push("cam".into());
        assert!(plan(&cyc, "larpcity", &[], &["cam".into()]).unwrap_err().contains("circular"));
        // either one: the first listed when none is in, nothing when one is
        let mut alt = all.clone();
        alt.push(entry("vicehook", &[], &["kerosene"], ""));
        alt.push(entry("guard", &["kerosene|vicehook"], &[], ""));
        assert_eq!(plan(&alt, "larpcity", &[], &["guard".into()]).unwrap(), ["kerosene", "guard"]);
        let vh = vec![Installed { id: "vicehook".into(), name: "ViceHook".into(), ..Default::default() }];
        assert_eq!(plan(&alt, "larpcity", &vh, &["guard".into()]).unwrap(), ["guard"]);
        // with VISE in, Kerosene would clash: ViceHook is taken instead
        let vise_in = vec![Installed { id: "vise".into(), name: "VISE".into(), loader: "xinput1_4.dll".into(), ..Default::default() }];
        assert_eq!(plan(&alt, "larpcity", &vise_in, &["guard".into()]).unwrap(), ["vicehook", "guard"]);
    }

    #[test]
    fn pictures_only_from_github() {
        let page = "https://github.com/a/b";
        assert!(image_allowed(page, "https://raw.githubusercontent.com/a/b/main/x.png"));
        assert!(image_allowed(page, "https://github.com/user-attachments/assets/123"));
        assert!(!image_allowed(page, "https://raw.githubusercontent.com/other/b/main/x.png"));
        assert!(!image_allowed(page, "https://example.com/x.png"));
    }

    #[test]
    fn downloads_only_from_the_mods_own_github() {
        let mut e = catalog_file().mods.remove(0);
        let mut b = e.builds[0].clone();
        b.url = "https://example.com/x.zip".into();
        assert!(check_entry(&e, &b).is_err());
        b.url = "https://github.com/someone-else/repo/releases/download/v1/x.zip".into();
        assert!(check_entry(&e, &b).is_err());
        e.page = "https://gitlab.com/a/b".into();
        assert!(check_entry(&e, &e.builds[0].clone()).is_err());
    }

    #[test]
    fn paths_that_leave_the_folder_are_refused() {
        assert!(safe_rel("../x.dll").is_none());
        assert!(safe_rel("C:/Windows/x.dll").is_none());
        assert!(safe_rel("/etc/x").is_none());
        assert!(safe_rel("a/../../x").is_none());
        assert_eq!(safe_rel("plugins/a.asi").unwrap(), PathBuf::from("plugins/a.asi"));
    }

    fn fake_larp(name: &str) -> (PathBuf, Paths) {
        let root = std::env::temp_dir().join(format!("ocaso-tienda-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::create_dir_all(root.join("data")).unwrap();
        fs::write(root.join("bin").join("larp.exe"), b"MZ").unwrap();
        let paths = Paths::new(&root.to_string_lossy()).unwrap();
        (root, paths)
    }

    /// A store entry whose build is a zip made here, put where Ocaso keeps its downloads, so it
    /// installs without the internet.
    fn local_build(paths: &Paths, version: &str, files: &[(&str, &[u8])], library: &str, beside: &[&str]) -> Entry {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            for (name, bytes) in files {
                z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(bytes).unwrap();
            }
            z.finish().unwrap();
        }
        let bytes = buf.into_inner();
        let sha: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        fs::create_dir_all(cache_dir(paths)).unwrap();
        fs::write(cache_dir(paths).join(format!("{}.bin", cache_key("prueba", version))), &bytes).unwrap();
        let b = Build {
            ports: vec!["larpcity".into()],
            version: version.into(),
            url: "https://github.com/a/prueba/releases/download/v1/prueba.zip".into(),
            sha256: sha,
            library: library.into(),
            beside_exe: beside.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        };
        Entry { id: "prueba".into(), name: "Prueba".into(), page: "https://github.com/a/prueba".into(), builds: vec![b], ..Default::default() }
    }

    /// An update keeps the player's on/off per profile, brings what the mod wrote, and never a file
    /// the old version shipped that the new one renamed or dropped.
    #[test]
    fn an_update_keeps_choices_and_drops_old_files() {
        crate::util::TEST_IGNORE_RUNNING_GAME.store(true, std::sync::atomic::Ordering::SeqCst);
        let (root, paths) = fake_larp("update-lib");
        let v1 = local_build(&paths, "1.0", &[("Foo.asi", b"asi 1"), ("Foo/a.dll", b"a"), ("Foo/notes.txt", b"old")], ".", &[]);
        install(&paths, &v1, |_, _, _| ()).unwrap();
        let l1 = installed(&paths).remove(0).library_id;
        assert!(crate::mods::enabled_in(&paths, &l1, crate::util::Profile::Sandbox));
        crate::mods::set_enabled(&paths, &l1, crate::util::Profile::Sandbox, false).unwrap();
        fs::write(crate::mods::library_dir(&paths, &l1).join("Foo").join("mine.txt"), b"mine").unwrap();
        let v2 = local_build(&paths, "2.0", &[("Foo.asi", b"asi 2"), ("Foo/b.dll", b"b")], ".", &[]);
        install(&paths, &v2, |_, _, _| ()).unwrap();
        let i = installed(&paths).remove(0);
        assert_eq!(i.shipped, ["Foo.asi", "Foo/b.dll"]);
        let lib = crate::mods::library_dir(&paths, &i.library_id);
        assert!(lib.join("Foo").join("mine.txt").is_file(), "what the mod wrote comes along");
        assert!(!lib.join("Foo").join("a.dll").exists() && !lib.join("Foo").join("notes.txt").exists(), "what v1 shipped does not");
        assert!(crate::mods::enabled_in(&paths, &i.library_id, crate::util::Profile::Main));
        assert!(!crate::mods::enabled_in(&paths, &i.library_id, crate::util::Profile::Sandbox), "off where the player had it off");
        let _ = fs::remove_dir_all(&root);
    }

    /// An update that fails halfway beside the exe leaves the old version's files as they were.
    #[test]
    fn a_failed_update_leaves_the_old_version_working() {
        crate::util::TEST_IGNORE_RUNNING_GAME.store(true, std::sync::atomic::Ordering::SeqCst);
        let (root, paths) = fake_larp("update-fail");
        let bin = root.join("bin");
        let v1 = local_build(&paths, "1.0", &[("loader.dll", b"loader 1"), ("x.dll", b"x 1")], "", &["loader.dll", "x.dll"]);
        install(&paths, &v1, |_, _, _| ()).unwrap();
        // v2 also brings y.dll, and something there cannot be backed up (a folder): it fails at that point
        fs::create_dir_all(bin.join("y.dll")).unwrap();
        let v2 = local_build(&paths, "2.0", &[("loader.dll", b"loader 2"), ("x.dll", b"x 2"), ("y.dll", b"y")], "", &["loader.dll", "x.dll", "y.dll"]);
        assert!(install(&paths, &v2, |_, _, _| ()).is_err());
        assert_eq!(fs::read(bin.join("loader.dll")).unwrap(), b"loader 1");
        assert_eq!(fs::read(bin.join("x.dll")).unwrap(), b"x 1");
        assert_eq!(installed(&paths)[0].version, "1.0");
        let _ = fs::remove_dir_all(&root);
    }

    /// Every mod of the catalogue for real, each in a fresh test LarpCity (and VODKA when it is for
    /// it): what it needs first, then it; every file where the catalogue says; then everything
    /// removed and the folders as they were. OCASO_SOLO=id1,id2 limits it to some mods.
    #[test]
    #[ignore = "downloads every mod of the catalogue from GitHub"]
    fn real_every_mod_installs_and_goes() {
        crate::util::TEST_IGNORE_RUNNING_GAME.store(true, std::sync::atomic::Ordering::SeqCst);
        let c = catalog_file();
        let only: Vec<String> = std::env::var("OCASO_SOLO").map(|s| s.split(',').map(|x| x.trim().to_string()).collect()).unwrap_or_default();
        let mut failed = vec![];
        for e in c.mods.iter().filter(|e| only.is_empty() || only.contains(&e.id)) {
            for kind in ["larpcity", "vodka"] {
                if pick_build(e, kind, None).is_none() {
                    continue;
                }
                let tag = format!("{}-{kind}", e.id);
                let root = std::env::temp_dir().join(format!("ocaso-todos-{tag}-{}", std::process::id()));
                let _ = fs::remove_dir_all(&root);
                if kind == "vodka" {
                    fs::create_dir_all(root.join("shader-replace")).unwrap();
                    fs::write(root.join("vodka.exe"), b"MZ").unwrap();
                } else {
                    fs::create_dir_all(root.join("bin")).unwrap();
                    fs::create_dir_all(root.join("data")).unwrap();
                    fs::write(root.join("bin").join("larp.exe"), b"MZ").unwrap();
                }
                let paths = Paths::new(&root.to_string_lossy()).unwrap();
                assert_eq!(paths.vodka, kind == "vodka");
                let before = { let mut v = vec![]; files_under(&root, &root, &mut v); v.sort(); v };
                let r = (|| -> Res<()> {
                    let order = plan(&c.mods, kind, &[], &[e.id.clone()])?;
                    for id in &order {
                        let x = c.mods.iter().find(|m| &m.id == id).unwrap();
                        install(&paths, x, |_, _, _| ())?;
                    }
                    for i in installed(&paths) {
                        for p in &i.placed {
                            if !exe_dir(&paths).join(p).is_file() {
                                return Err(format!("{}: falta {p} junto al exe", i.id));
                            }
                        }
                        if !i.library_id.is_empty() {
                            let mut files = vec![];
                            let d = crate::mods::library_dir(&paths, &i.library_id);
                            files_under(&d, &d, &mut files);
                            if files.iter().filter(|f| f.as_path() != Path::new("mod.json")).count() == 0 {
                                return Err(format!("{}: su biblioteca está vacía", i.id));
                            }
                        }
                    }
                    if !history(&paths).iter().all(|h| h.ok) {
                        return Err("el historial tiene un fallo".into());
                    }
                    for id in order.iter().rev() {
                        remove(&paths, id)?;
                    }
                    let mut after = vec![];
                    files_under(&root, &root, &mut after);
                    after.retain(|f| !f.starts_with("enhanced"));
                    after.sort();
                    if after != before {
                        return Err(format!("quedan archivos tras quitarlo: {:?}", after.iter().filter(|f| !before.contains(f)).collect::<Vec<_>>()));
                    }
                    Ok(())
                })();
                match &r {
                    Ok(()) => println!("ok    {tag}"),
                    Err(x) => {
                        println!("FALLO {tag}: {x}");
                        failed.push(format!("{tag}: {x}"));
                    }
                }
                let _ = fs::remove_dir_all(&root);
            }
        }
        assert!(failed.is_empty(), "{failed:#?}");
    }

    /// Kerosene for real, into a test LarpCity: library mod, loader in bin\, never co-op; another
    /// mod's loader is refused; an update keeps what it wrote; removal brings back the old file.
    #[test]
    #[ignore = "downloads Kerosene (4 MB) from GitHub"]
    fn real_kerosene_in_a_test_larpcity() {
        let c = catalog_file();
        let k = c.mods.iter().find(|e| e.id == "kerosene").unwrap().clone();
        let v = c.mods.iter().find(|e| e.id == "vise").unwrap().clone();
        let (root, paths) = fake_larp("k");
        // Someone else's xinput1_4.dll is there: refused, nothing changes.
        fs::write(root.join("bin").join("xinput1_4.dll"), b"otro").unwrap();
        assert!(install(&paths, &k, |_, _, _| ()).unwrap_err().contains("otro mod"));
        fs::remove_file(root.join("bin").join("xinput1_4.dll")).unwrap();
        let line = install(&paths, &k, |_, _, _| ()).unwrap();
        println!("{line}");
        assert!(root.join("bin").join("xinput1_4.dll").is_file());
        let i = installed(&paths).remove(0);
        let lib = crate::mods::library_dir(&paths, &i.library_id);
        assert!(lib.join("ViceHook.dll").is_file() && lib.join("Kerosene.asi").is_file() && lib.join("Kerosene").join("peds.txt").is_file());
        assert!(crate::mods::enabled_in(&paths, &i.library_id, crate::util::Profile::Main));
        assert!(!crate::mods::enabled_in(&paths, &i.library_id, crate::util::Profile::Coop));
        assert!(crate::mods::set_enabled(&paths, &i.library_id, crate::util::Profile::Coop, true).is_err(), "a trainer never goes into co-op");
        // VISE uses the same loader: blocked while Kerosene is in.
        let s = shop(&paths, "Prueba", Ok(c.clone()));
        assert!(s.offers.iter().find(|o| o.entry.id == "vise").unwrap().blocked.contains("Kerosene"));
        assert!(install(&paths, &v, |_, _, _| ()).is_err());
        // Something Kerosene wrote while playing survives a reinstall.
        fs::write(lib.join("Kerosene").join("mis-coches.txt"), b"x").unwrap();
        install(&paths, &k, |_, _, _| ()).unwrap();
        let i2 = installed(&paths).remove(0);
        assert!(crate::mods::library_dir(&paths, &i2.library_id).join("Kerosene").join("mis-coches.txt").is_file());
        assert!(!lib.exists() || i2.library_id == i.library_id, "the old library copy goes");
        println!("{}", remove(&paths, "kerosene").unwrap());
        assert!(!root.join("bin").join("xinput1_4.dll").exists());
        assert!(installed(&paths).is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    /// VISE for real: everything beside larp.exe, its vise.ini kept, co-op refused while it is in,
    /// and removal brings back a file it replaced.
    #[test]
    #[ignore = "downloads VISE (4 MB) from GitHub"]
    fn real_vise_in_a_test_larpcity() {
        let c = catalog_file();
        let v = c.mods.iter().find(|e| e.id == "vise").unwrap().clone();
        let (root, paths) = fake_larp("v");
        let bin = root.join("bin");
        fs::write(bin.join("vise.ini"), b"[vise]\nmio=1\n").unwrap();
        fs::create_dir_all(bin.join("licenses")).unwrap();
        fs::write(bin.join("licenses").join("VISE.txt"), b"de antes").unwrap();
        println!("{}", install(&paths, &v, |_, _, _| ()).unwrap());
        assert!(bin.join("xinput1_4.dll").is_file() && bin.join("vise_core.dll").is_file() && bin.join("plugins").join("vise-menu.asi").is_file());
        assert_eq!(fs::read(bin.join("vise.ini")).unwrap(), b"[vise]\nmio=1\n", "its settings stay");
        assert!(!bin.join("plugins").join(".disabled").exists() && !bin.join("Install-VISE.cmd").exists());
        assert_eq!(trainer_beside_exe(&paths).as_deref(), Some("VISE"));
        remove(&paths, "vise").unwrap();
        assert!(!bin.join("xinput1_4.dll").exists() && !bin.join("plugins").exists());
        assert_eq!(fs::read(bin.join("licenses").join("VISE.txt")).unwrap(), b"de antes");
        assert!(bin.join("vise.ini").is_file() && bin.join("larp.exe").is_file());
        let _ = fs::remove_dir_all(&root);
    }

    /// The add-ons for real: each needs its framework first, single files land in VISE's
    /// scripts\, only the files a mod needs go in, and a framework cannot go while an add-on uses it.
    #[test]
    #[ignore = "downloads about 10 MB of mods from GitHub"]
    fn real_addons_in_a_test_larpcity() {
        crate::util::TEST_IGNORE_RUNNING_GAME.store(true, std::sync::atomic::Ordering::SeqCst);
        let c = catalog_file();
        let get = |id: &str| c.mods.iter().find(|e| e.id == id).unwrap().clone();
        let (root, paths) = fake_larp("addons");
        let bin = root.join("bin");
        assert!(install(&paths, &get("lightbar"), |_, _, _| ()).unwrap_err().contains("necesita vise"));
        install(&paths, &get("vise"), |_, _, _| ()).unwrap();
        install(&paths, &get("lightbar"), |_, _, _| ()).unwrap();
        assert!(bin.join("scripts").join("lightbar.luau").is_file());
        install(&paths, &get("modmee"), |_, _, _| ()).unwrap();
        assert!(bin.join("plugins").join("modmee.asi").is_file() && bin.join("plugins").join("modmee_core").join("modmee_core.dll").is_file());
        assert!(!bin.join("source").exists() && !bin.join("assets").exists());
        install(&paths, &get("quicksilver"), |_, _, _| ()).unwrap();
        install(&paths, &get("flying-cars"), |_, _, _| ()).unwrap();
        install(&paths, &get("simplecamera-vise"), |_, _, _| ()).unwrap();
        assert!(bin.join("plugins").join("SimpleCamera.asi").is_file() && bin.join("plugins").join("FlyingCars.asi").is_file() && bin.join("quicksilver.ini").is_file());
        assert!(remove(&paths, "vise").unwrap_err().contains("lo necesita"));
        for id in ["lightbar", "modmee", "quicksilver", "flying-cars", "simplecamera-vise", "vise"] {
            remove(&paths, id).unwrap();
        }
        assert!(!bin.join("plugins").exists() && !bin.join("scripts").exists() && !bin.join("xinput1_4.dll").exists());
        // The Kerosene side and a mod on its own: only the files each needs go into the library.
        install(&paths, &get("kerosene"), |_, _, _| ()).unwrap();
        for id in ["spotify-radio", "imz-map-editor", "simplecamera-kerosene"] {
            install(&paths, &get(id), |_, _, _| ()).unwrap();
        }
        let files = |id: &str| {
            let i = installed(&paths).into_iter().find(|i| i.id == id).unwrap();
            let mut v = vec![];
            crate::mods::library_dir(&paths, &i.library_id).read_dir().unwrap().flatten().for_each(|e| v.push(e.file_name().to_string_lossy().into_owned()));
            v.sort();
            v
        };
        assert_eq!(files("spotify-radio"), ["SpotifyRadio.asi", "mod.json"]);
        assert_eq!(files("imz-map-editor"), ["IMZMapEditor", "IMZMapEditor.asi", "mod.json"]);
        assert_eq!(files("simplecamera-kerosene"), ["SimpleCamera.asi", "mod.json"]);
        assert!(remove(&paths, "kerosene").is_err());
        let _ = fs::remove_dir_all(&root);
    }

    /// Ocaso Música desde su ficha local, con la instalación real de la tienda, en un LarpCity
    /// de prueba que ya tiene Kerosene y Spotify Radio. El zip va a la carpeta de descargas de
    /// Ocaso (el mismo camino que una descarga: se comprueba su SHA-256). Comprueba que convive,
    /// que no entra en co-op, que no toca las partidas y que al quitarlo todo queda como estaba.
    /// OCASO_FICHA_LOCAL=ficha.json OCASO_ZIP_LOCAL=OcasoMusica-x.zip
    #[test]
    #[ignore = "baja Kerosene y Spotify Radio de GitHub; necesita la ficha y el zip locales"]
    fn real_ocaso_musica_local() {
        let ficha = std::env::var("OCASO_FICHA_LOCAL").expect("OCASO_FICHA_LOCAL");
        let zip = std::env::var("OCASO_ZIP_LOCAL").expect("OCASO_ZIP_LOCAL");
        let om: Entry = serde_json::from_str(&fs::read_to_string(ficha).unwrap()).unwrap();
        let b = om.builds[0].clone();
        check_entry(&om, &b).unwrap();
        let c = catalog_file();
        let get = |id: &str| c.mods.iter().find(|e| e.id == id).unwrap().clone();
        let (root, paths) = fake_larp("ocaso-musica");
        fs::write(root.join("data").join("partida-de-prueba.sav"), b"partida").unwrap();
        install(&paths, &get("kerosene"), |_, _, _| ()).unwrap();
        install(&paths, &get("spotify-radio"), |_, _, _| ()).unwrap();
        fn foto(base: &Path) -> Vec<(String, String)> {
            let mut v = vec![];
            files_under(base, base, &mut v);
            let mut out: Vec<(String, String)> = v
                .into_iter()
                .map(|p| (p.to_string_lossy().replace('\\', "/"), sha256_of(&base.join(&p)).unwrap_or_default()))
                .filter(|(r, _)| !r.contains("tienda/historial.jsonl") && !r.contains("tienda/descargas/"))
                .collect();
            out.sort();
            out
        }
        // Ocaso apunta en mods-active.json lo que coloca al jugar: se crea antes de la foto.
        crate::mods::sync_none(&paths).unwrap();
        let antes = foto(&root);
        // Un zip con otro hash no se instala (intentaría bajarlo de su GitHub, que no existe).
        let mut mal = om.clone();
        mal.builds[0].sha256 = "0".repeat(64);
        fs::create_dir_all(cache_dir(&paths)).unwrap();
        fs::copy(&zip, cache_dir(&paths).join(format!("{}.bin", cache_key(&om.id, &b.version)))).unwrap();
        assert!(install(&paths, &mal, |_, _, _| ()).is_err(), "un SHA-256 distinto se rechaza");
        assert_eq!(foto(&root), antes, "un rechazo no deja nada");
        println!("{}", install(&paths, &om, |_, _, _| ()).unwrap());
        let i = installed(&paths).into_iter().find(|i| i.id == "ocaso-musica").unwrap();
        let lib = crate::mods::library_dir(&paths, &i.library_id);
        let mut en_lib: Vec<String> = lib.read_dir().unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        en_lib.sort();
        assert_eq!(en_lib, ["OcasoMusica.asi", "mod.json"]);
        assert!(crate::mods::enabled_in(&paths, &i.library_id, crate::util::Profile::Main));
        assert!(!crate::mods::enabled_in(&paths, &i.library_id, crate::util::Profile::Coop), "nunca en co-op");
        assert!(remove(&paths, "kerosene").is_err(), "Kerosene no se puede quitar mientras Ocaso Música lo necesita");
        // Al jugar, Ocaso lo pone en mods\ junto a Kerosene.asi y SpotifyRadio.asi.
        crate::mods::sync(&paths, crate::util::Profile::Main).unwrap();
        for f in ["OcasoMusica.asi", "Kerosene.asi", "SpotifyRadio.asi", "ViceHook.dll"] {
            assert!(root.join("mods").join(f).is_file(), "{f} en mods");
        }
        crate::mods::sync(&paths, crate::util::Profile::Coop).unwrap();
        assert!(!root.join("mods").join("OcasoMusica.asi").exists(), "en co-op no se coloca");
        crate::mods::sync_none(&paths).unwrap();
        println!("{}", remove(&paths, "ocaso-musica").unwrap());
        assert_eq!(foto(&root), antes, "al quitarlo, la carpeta queda como estaba");
        assert_eq!(fs::read(root.join("data").join("partida-de-prueba.sav")).unwrap(), b"partida");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn keys_are_written_one_way() {
        assert_eq!(normalize_hotkey("f11").as_deref(), Some("F11"));
        assert_eq!(normalize_hotkey(" shift + ctrl + o ").as_deref(), Some("Ctrl+Shift+O"));
        assert_eq!(normalize_hotkey("Ctrl+Mayús+F8").as_deref(), Some("Ctrl+Shift+F8"));
        assert_eq!(normalize_hotkey("AvPág").as_deref(), Some("PgDn"));
        assert_eq!(normalize_hotkey("Insert").as_deref(), Some("Insert"));
        for bad in ["", "Ctrl", "Ctrl+Shift", "F25", "Ctrl+Ctrl+A", "A+B", "Ctrl+Shift+Alt+A", "Hyper"] {
            assert!(normalize_hotkey(bad).is_none(), "{bad}");
        }
        let e = Entry { id: "x".into(), hotkeys: vec!["f4".into()], ..Default::default() };
        assert_eq!(effective_hotkeys(&e, &Build::default()), ["F4"]);
        assert_eq!(effective_hotkeys(&e, &Build { hotkeys: vec!["F5".into()], ..Default::default() }), ["F5"]);
    }

    #[test]
    fn the_catalogue_keys_are_valid_and_achievements_says_f11() {
        let c = catalog_file();
        for e in &c.mods {
            for k in e.hotkeys.iter().chain(e.builds.iter().flat_map(|b| b.hotkeys.iter())) {
                assert!(normalize_hotkey(k).as_deref() == Some(k.as_str()), "{}: {k} se escribe como {:?}", e.id, normalize_hotkey(k));
            }
        }
        let a = c.mods.iter().find(|e| e.id == ACHIEVEMENTS_ID).unwrap();
        assert_eq!(effective_hotkeys(a, &a.builds[0]), ["F11"]);
    }

    #[test]
    fn clashes_with_the_port_and_other_mods() {
        let k = |id: &str, name: &str, keys: &[&str], req: &[&str]| ModKeys { id: id.into(), name: name.into(), keys: keys.iter().map(|s| s.to_string()).collect(), requires: req.iter().map(|s| s.to_string()).collect() };
        let others = vec![k("larp-achievements", "SumoNoir Achievements", &["F11"], &[]), k("riptide", "Riptide", &["F4", "PgUp", "F11"], &[]), k("kerosene", "Kerosene", &["F4"], &[])];
        // VODKA dismisses its warnings with F11; LarpCity does not use it
        let c = clashes_for("vodka", "larp-achievements", &["F11".into()], &[], &others);
        assert_eq!(c.len(), 2);
        assert!(c[0].port && c[0].with == "VODKA" && c[0].what.contains("avisos"));
        assert!(!c[1].port && c[1].with == "Riptide");
        assert_eq!(clashes_for("larpcity", "larp-achievements", &["F11".into()], &[], &others).len(), 1);
        // a Kerosene addon on Kerosene's own key is how it is meant to work
        assert!(clashes_for("vodka", "spooner", &["F4".into()], &["kerosene".into()], &[others[2].clone()]).is_empty());
        let s = clash_sentence(&c, true);
        assert_eq!(s, "Ojo, teclas repetidas: F11 (VODKA), F11 (Riptide). Puedes cambiar la suya en «teclas de los mods».");
    }

    #[test]
    fn an_ini_value_is_changed_and_nothing_else() {
        let t = "; key: opens the list\r\n;      (larp takes F6, F7, F8, F9, F10)\r\nkey = F11\r\npad = LB+RB+Down\r\n";
        assert_eq!(set_ini_value(t, "key", "F12"), "; key: opens the list\r\n;      (larp takes F6, F7, F8, F9, F10)\r\nkey = F12\r\npad = LB+RB+Down\r\n");
        assert_eq!(ini_key(t, "key").as_deref(), Some("F11"));
        assert_eq!(set_ini_value("theme = own", "key", "F12"), "theme = own\nkey = F12\n");
        assert_eq!(set_ini_value("", "key", "F12"), "key = F12\n");
    }

    #[test]
    fn the_achievements_key_moves_in_every_profile_with_a_copy_first() {
        crate::util::TEST_IGNORE_RUNNING_GAME.store(true, std::sync::atomic::Ordering::SeqCst);
        let (root, paths) = fake_larp("teclas");
        assert!(set_achievements_key(&paths, "F12").is_err(), "not installed");
        save_installed(&paths, &Installed { id: ACHIEVEMENTS_ID.into(), name: "SumoNoir Achievements".into(), version: "3.1.1".into(), hotkeys: vec!["F11".into()], ..Default::default() }).unwrap();
        let main = paths.data_dir(Profile::Main).join("achievements");
        fs::create_dir_all(&main).unwrap();
        fs::write(main.join("config.ini"), "theme = xbox\nkey = F11\n").unwrap();
        fs::create_dir_all(paths.data_dir(Profile::Sandbox).join("achievements")).unwrap();
        let r = hotkey_report(&paths, "LarpCity", None);
        let a = r.achievements.unwrap();
        assert_eq!((a.current.as_str(), a.suggested.as_str(), a.files.len()), ("F11", "F12", 2));
        assert!(r.clashes.is_empty(), "LarpCity does not use F11");
        for refused in ["F8", "F10", "Esc", "nada"] {
            assert!(set_achievements_key(&paths, refused).is_err(), "{refused}");
        }
        println!("{}", set_achievements_key(&paths, "f12").unwrap());
        assert_eq!(fs::read_to_string(main.join("config.ini")).unwrap(), "theme = xbox\nkey = F12\n");
        assert_eq!(fs::read_to_string(paths.data_dir(Profile::Sandbox).join("achievements").join("config.ini")).unwrap(), "key = F12\n");
        assert_eq!(crate::util::count_files(&paths.backups().join("config")), 1, "a copy of the file that existed");
        assert_eq!(hotkey_report(&paths, "LarpCity", None).mods[0].keys, ["F12"], "the key is read back from its file");
        let _ = fs::remove_dir_all(&root);
    }
}
