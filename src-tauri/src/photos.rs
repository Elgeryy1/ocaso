//! The Photo Mode gallery. VODKA 0.7.7 and later save a full-size SDR PNG when the player uses the
//! game's capture action in Photo Mode: `<data folder>\screenshots\photo-<ms>-<pid>-<id>.png`, the
//! data folder being the one Ocaso gives it in LARP_DATA_DIR (`data`, `data-sandbox`...) (VODKA
//! README, «Photo mode export»). Ocaso only reads those files: it lists them, makes small copies for
//! the page (kept in its own cache, never beside the photos), opens their folder, copies one to the
//! clipboard and sends one to the Recycle Bin when the player asks. It never deletes a photo for good.

use crate::util::{err, Paths, Profile, Res};
use serde::Serialize;
use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};

/// Width of the small copies in the grid, and of the larger one shown when a photo is opened.
const THUMB_W: u32 = 400;
const VIEW_W: u32 = 1600;
/// How many small copies the cache keeps (the oldest go first).
const CACHE_KEEP: usize = 400;
/// Bigger than this is not a game capture: it is not decoded.
const MAX_FILE: u64 = 300 * 1024 * 1024;
const MAX_PIXELS: u64 = 16384 * 16384;

#[derive(Serialize, Clone, Debug)]
pub struct Photo {
    pub path: String,
    pub name: String,
    pub size: u64,
    /// When it was taken, dd/mm/aaaa hh:mm (from its name, else from the file).
    pub taken: String,
    pub taken_ts: i64,
    pub width: u32,
    pub height: u32,
    pub port_id: String,
    pub port_name: String,
    /// "main", "sandbox" or "coop".
    pub profile: String,
}

/// A screenshots folder of one port and profile.
#[derive(Serialize, Clone, Debug)]
pub struct Place {
    pub port_id: String,
    pub port_name: String,
    pub profile: String,
    pub dir: String,
    pub exists: bool,
    pub count: usize,
    pub bytes: u64,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Gallery {
    pub places: Vec<Place>,
    /// Newest first; only the port and profile asked for, when one was.
    pub photos: Vec<Photo>,
}

/// The folder VODKA writes captures to for a profile.
pub fn screenshots_dir(paths: &Paths, profile: Profile) -> PathBuf {
    paths.data_dir(profile).join("screenshots")
}

/// `photo-<ms>-<pid>-<id>.png`: the milliseconds since 1970 it was taken at.
pub fn taken_ms(name: &str) -> Option<i64> {
    let rest = name.strip_prefix("photo-")?;
    let ms: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if ms.len() < 10 || !rest[ms.len()..].starts_with('-') {
        return None;
    }
    ms.parse().ok()
}

fn fmt_ts(secs: i64) -> String {
    chrono::DateTime::from_timestamp(secs, 0)
        .map(|d| d.with_timezone(&chrono::Local).format("%d/%m/%Y %H:%M").to_string())
        .unwrap_or_default()
}

/// Width and height from the PNG header (IHDR), without decoding the picture.
pub fn png_size(path: &Path) -> Option<(u32, u32)> {
    let mut head = [0u8; 24];
    File::open(path).ok()?.read_exact(&mut head).ok()?;
    if &head[..8] != b"\x89PNG\r\n\x1a\n" || &head[12..16] != b"IHDR" {
        return None;
    }
    Some((u32::from_be_bytes(head[16..20].try_into().ok()?), u32::from_be_bytes(head[20..24].try_into().ok()?)))
}

fn is_png(p: &Path) -> bool {
    p.extension().is_some_and(|x| x.eq_ignore_ascii_case("png"))
}

/// The photos of one folder, newest first.
pub fn photos_in(dir: &Path, port_id: &str, port_name: &str, profile: Profile) -> Vec<Photo> {
    let mut out: Vec<Photo> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| is_png(&e.path()) && e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            let meta = e.metadata().ok();
            let mtime = meta.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0);
            let ts = taken_ms(&name).map(|ms| ms / 1000).unwrap_or(mtime);
            let (width, height) = png_size(&p).unwrap_or((0, 0));
            Photo {
                path: p.to_string_lossy().into_owned(),
                name,
                size: meta.map(|m| m.len()).unwrap_or(0),
                taken: fmt_ts(ts),
                taken_ts: ts,
                width,
                height,
                port_id: port_id.into(),
                port_name: port_name.into(),
                profile: profile.key().into(),
            }
        })
        .collect();
    out.sort_by(|a, b| b.taken_ts.cmp(&a.taken_ts).then_with(|| b.name.cmp(&a.name)));
    out
}

/// (port id, port name, its folder) for every LarpCity and VODKA in the list.
pub type PortRef = (String, String, PathBuf);

/// Every screenshots folder of these ports (historia and sandbox always, online when it has one) and,
/// filtered to `port`/`profile` when given, their photos.
pub fn gallery(ports: &[PortRef], port: Option<&str>, profile: Option<&str>) -> Gallery {
    let mut g = Gallery::default();
    for (id, name, root) in ports {
        let Ok(paths) = Paths::new(&root.to_string_lossy()) else { continue };
        for prof in [Profile::Main, Profile::Sandbox, Profile::Coop] {
            let dir = screenshots_dir(&paths, prof);
            let exists = dir.is_dir();
            if !exists && (prof == Profile::Coop || !paths.vodka) {
                continue;
            }
            let photos = if exists { photos_in(&dir, id, name, prof) } else { vec![] };
            g.places.push(Place {
                port_id: id.clone(),
                port_name: name.clone(),
                profile: prof.key().into(),
                dir: dir.to_string_lossy().into_owned(),
                exists,
                count: photos.len(),
                bytes: photos.iter().map(|p| p.size).sum(),
            });
            if port.is_none_or(|p| p == id) && profile.is_none_or(|p| p == prof.key()) {
                g.photos.extend(photos);
            }
        }
    }
    g.photos.sort_by(|a, b| b.taken_ts.cmp(&a.taken_ts).then_with(|| b.name.cmp(&a.name)));
    g
}

/// A path the page sent, accepted only when it is a .png directly inside one of these screenshots
/// folders (nothing else on the disk can be read, copied or thrown away through here).
pub fn checked_photo(ports: &[PortRef], path: &str) -> Res<PathBuf> {
    let p = PathBuf::from(path);
    if !is_png(&p) {
        return Err("esa foto no es un PNG".into());
    }
    let canon = p.canonicalize().map_err(|_| "esa foto ya no está".to_string())?;
    let parent = canon.parent().ok_or("esa foto no está en una carpeta de capturas")?;
    for (_, _, root) in ports {
        let Ok(paths) = Paths::new(&root.to_string_lossy()) else { continue };
        for prof in [Profile::Main, Profile::Sandbox, Profile::Coop] {
            if screenshots_dir(&paths, prof).canonicalize().is_ok_and(|d| d == parent) {
                return Ok(canon);
            }
        }
    }
    Err("esa foto no está en una carpeta de capturas de tus ports".into())
}

// ---------------------------------------------------------------------------------------------
// Small copies
// ---------------------------------------------------------------------------------------------

/// A copy of the PNG at `src` at most `max_w` pixels wide (same proportions), as PNG bytes. Read row
/// by row and averaged into boxes, so a 4K or 8K capture never sits whole in memory. Alpha is left
/// out (game captures are opaque).
pub fn thumbnail_png(src: &Path, max_w: u32) -> Res<Vec<u8>> {
    let len = fs::metadata(src).map_err(err("leer la foto"))?.len();
    if len > MAX_FILE {
        return Err("la foto es demasiado grande para la vista previa: ábrela con el visor de Windows".into());
    }
    let f = File::open(src).map_err(err("abrir la foto"))?;
    let mut dec = png::Decoder::new(BufReader::new(f));
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = dec.read_info().map_err(|e| format!("la foto no es un PNG que se pueda leer ({e})"))?;
    let (w, h, interlaced) = {
        let i = reader.info();
        (i.width, i.height, i.interlaced)
    };
    if w == 0 || h == 0 || (w as u64) * (h as u64) > MAX_PIXELS {
        return Err("la foto tiene un tamaño que no parece de una captura".into());
    }
    let ch = match reader.output_color_type().0 {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb | png::ColorType::Indexed => 3,
        png::ColorType::Rgba => 4,
    };
    let tw = w.min(max_w.max(1));
    let th = ((h as u64 * tw as u64 + w as u64 / 2) / w as u64).max(1) as u32;
    let mut acc = vec![0u32; (tw * th * 3) as usize];
    let mut cnt = vec![0u32; (tw * th) as usize];
    let xmap: Vec<usize> = (0..w).map(|x| (x as u64 * tw as u64 / w as u64) as usize).collect();
    let mut add_row = |y: u32, row: &[u8]| {
        let base = (y as u64 * th as u64 / h as u64) as usize * tw as usize;
        for (x, tx) in xmap.iter().enumerate() {
            let Some(px) = row.get(x * ch..x * ch + ch) else { break };
            let (r, g, b) = if ch < 3 { (px[0], px[0], px[0]) } else { (px[0], px[1], px[2]) };
            let i = base + tx;
            acc[i * 3] += r as u32;
            acc[i * 3 + 1] += g as u32;
            acc[i * 3 + 2] += b as u32;
            cnt[i] += 1;
        }
    };
    if interlaced {
        let size = reader.output_buffer_size().ok_or("la foto es demasiado grande para la vista previa")?;
        let mut buf = vec![0u8; size];
        let fi = reader.next_frame(&mut buf).map_err(|e| format!("leer la foto: {e}"))?;
        for y in 0..h {
            let start = y as usize * fi.line_size;
            add_row(y, &buf[start..start + fi.line_size]);
        }
    } else {
        let mut y = 0u32;
        while let Some(row) = reader.next_row().map_err(|e| format!("leer la foto: {e}"))? {
            if y >= h {
                break;
            }
            add_row(y, row.data());
            y += 1;
        }
    }
    let mut out = vec![0u8; (tw * th * 3) as usize];
    for (i, c) in cnt.iter().enumerate() {
        let c = (*c).max(1);
        for k in 0..3 {
            out[i * 3 + k] = ((acc[i * 3 + k] + c / 2) / c) as u8;
        }
    }
    let mut bytes = vec![];
    {
        let mut enc = png::Encoder::new(&mut bytes, tw, th);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        let mut wr = enc.write_header().map_err(|e| format!("preparar la vista previa: {e}"))?;
        wr.write_image_data(&out).map_err(|e| format!("preparar la vista previa: {e}"))?;
        wr.finish().map_err(|e| format!("preparar la vista previa: {e}"))?;
    }
    Ok(bytes)
}

/// The small copy of `src` from Ocaso's cache, made the first time. Keyed by the photo's path, size
/// and time and the width asked for: a photo replaced under the same name gets a new one.
pub fn cached_thumbnail(cache: &Path, src: &Path, max_w: u32) -> Res<Vec<u8>> {
    let meta = fs::metadata(src).map_err(err("leer la foto"))?;
    let mtime = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0);
    let key = blake3::hash(format!("{}|{}|{}|{}", src.to_string_lossy().to_lowercase(), meta.len(), mtime, max_w).as_bytes()).to_hex();
    let file = cache.join(format!("{}.png", &key[..32]));
    if let Ok(b) = fs::read(&file) {
        if !b.is_empty() {
            return Ok(b);
        }
    }
    let bytes = thumbnail_png(src, max_w)?;
    if fs::create_dir_all(cache).is_ok() {
        let tmp = file.with_extension("part");
        if fs::write(&tmp, &bytes).is_ok() && fs::rename(&tmp, &file).is_err() {
            let _ = fs::remove_file(&tmp);
        }
        prune_cache(cache, CACHE_KEEP);
    }
    Ok(bytes)
}

/// Keeps the newest `keep` small copies (by time written).
fn prune_cache(cache: &Path, keep: usize) {
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = fs::read_dir(cache)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| is_png(&e.path()))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    if files.len() <= keep {
        return;
    }
    files.sort();
    let extra = files.len() - keep;
    for (_, p) in files.into_iter().take(extra) {
        let _ = fs::remove_file(p);
    }
}

fn data_url(bytes: &[u8]) -> String {
    use base64::Engine;
    format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}

// ---------------------------------------------------------------------------------------------
// Clipboard and Recycle Bin
// ---------------------------------------------------------------------------------------------

/// Puts the picture on the clipboard (as an image, for pasting in a chat or an editor) through
/// Windows' own .NET clipboard, in a hidden PowerShell. The path travels in an environment variable,
/// never inside the script.
pub fn copy_to_clipboard(photo: &Path) -> Res<()> {
    let script = "Add-Type -AssemblyName System.Windows.Forms, System.Drawing; $i = [System.Drawing.Image]::FromFile($env:OCASO_FOTO); try { [System.Windows.Forms.Clipboard]::SetImage($i) } finally { $i.Dispose() }";
    let out = crate::util::hidden_command("powershell")
        .args(["-NoProfile", "-STA", "-NonInteractive", "-Command", script])
        .env("OCASO_FOTO", photo)
        .output()
        .map_err(err("copiar la foto"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err("Windows no dejó copiar la foto al portapapeles".into())
    }
}

/// Sends the file to the Recycle Bin (it can be restored from there). Where a drive has no Recycle
/// Bin, Windows asks before deleting it for good instead of doing it silently.
#[cfg(windows)]
pub fn to_recycle_bin(file: &Path) -> Res<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING, FO_DELETE, SHFILEOPSTRUCTW};
    // SHFileOperation wants a plain path (no \\?\ prefix), ended by two NULs.
    let plain = file.to_string_lossy().trim_start_matches(r"\\?\").to_string();
    let mut from: Vec<u16> = std::ffi::OsStr::new(&plain).encode_wide().collect();
    from.extend([0, 0]);
    let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    op.wFunc = FO_DELETE;
    op.pFrom = from.as_ptr();
    op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT | FOF_WANTNUKEWARNING) as u16;
    let r = unsafe { SHFileOperationW(&mut op) };
    if r != 0 {
        return Err(format!("Windows no pudo mandar la foto a la papelera (código {r})"));
    }
    if op.fAnyOperationsAborted != 0 || Path::new(&plain).exists() {
        return Err("la foto no se ha mandado a la papelera".into());
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn to_recycle_bin(_file: &Path) -> Res<()> {
    Err("la papelera solo está en Windows".into())
}

// ---------------------------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------------------------

fn port_refs(state: &tauri::State<'_, crate::AppState>) -> Vec<PortRef> {
    let cfg = state.cfg.lock().unwrap();
    let mut v: Vec<PortRef> = cfg
        .ports
        .iter()
        .filter(|p| matches!(p.kind.as_str(), "larpcity" | "vodka"))
        .map(|p| (p.id.clone(), p.name.clone(), PathBuf::from(&p.root)))
        .collect();
    if v.is_empty() && !cfg.larp_root.is_empty() {
        v.push(("activo".into(), "LarpCity".into(), PathBuf::from(&cfg.larp_root)));
    }
    v
}

#[tauri::command]
pub async fn photos_list(state: tauri::State<'_, crate::AppState>, port: Option<String>, profile: Option<String>) -> Res<Gallery> {
    let ports = port_refs(&state);
    crate::blocking(move || Ok(gallery(&ports, port.as_deref(), profile.as_deref()))).await
}

/// A photo as a data: URL: the small copy, or with `big` a larger one for viewing.
#[tauri::command]
pub async fn photos_thumb(state: tauri::State<'_, crate::AppState>, path: String, big: Option<bool>) -> Res<String> {
    let ports = port_refs(&state);
    let cache = state.local_dir.join("fotos-miniaturas");
    crate::blocking(move || {
        let p = checked_photo(&ports, &path)?;
        cached_thumbnail(&cache, &p, if big.unwrap_or(false) { VIEW_W } else { THUMB_W }).map(|b| data_url(&b))
    })
    .await
}

/// Opens the photo's folder with the photo selected, or a port's screenshots folder.
#[tauri::command]
pub async fn photos_open_folder(state: tauri::State<'_, crate::AppState>, path: Option<String>, dir: Option<String>) -> Res<()> {
    if crate::console::is_console() {
        return Err("en modo consola no se abren carpetas; hazlo desde tu cuenta normal".into());
    }
    let ports = port_refs(&state);
    crate::blocking(move || {
        if let Some(path) = path {
            let p = checked_photo(&ports, &path)?;
            let plain = p.to_string_lossy().trim_start_matches(r"\\?\").to_string();
            crate::util::hidden_command("explorer.exe").arg(format!("/select,{plain}")).spawn().map_err(err("abrir el explorador"))?;
            return Ok(());
        }
        let want = dir.ok_or("¿qué carpeta?")?;
        let known = gallery(&ports, None, None).places.into_iter().find(|pl| pl.dir == want).ok_or("esa carpeta no es de capturas")?;
        fs::create_dir_all(&known.dir).map_err(err("crear la carpeta de capturas"))?;
        crate::util::hidden_command("explorer.exe").arg(&known.dir).spawn().map_err(err("abrir el explorador"))?;
        Ok(())
    })
    .await
}

/// Opens the photo itself with the program Windows uses for PNG files.
#[tauri::command]
pub async fn photos_open(state: tauri::State<'_, crate::AppState>, path: String) -> Res<()> {
    if crate::console::is_console() {
        return Err("en modo consola no se abren otros programas; hazlo desde tu cuenta normal".into());
    }
    let ports = port_refs(&state);
    crate::blocking(move || {
        let p = checked_photo(&ports, &path)?;
        let plain = p.to_string_lossy().trim_start_matches(r"\\?\").to_string();
        crate::util::hidden_command("explorer.exe").arg(plain).spawn().map_err(err("abrir la foto"))?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn photos_copy(state: tauri::State<'_, crate::AppState>, path: String) -> Res<()> {
    let ports = port_refs(&state);
    crate::blocking(move || copy_to_clipboard(&checked_photo(&ports, &path)?)).await
}

/// To the Recycle Bin, never deleted for good. The page asks the player first.
#[tauri::command]
pub async fn photos_trash(state: tauri::State<'_, crate::AppState>, path: String) -> Res<()> {
    let ports = port_refs(&state);
    crate::blocking(move || to_recycle_bin(&checked_photo(&ports, &path)?)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_png(path: &Path, w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 3]) {
        let mut data = Vec::with_capacity((w * h * 3) as usize);
        for y in 0..h {
            for x in 0..w {
                data.extend_from_slice(&f(x, y));
            }
        }
        let file = File::create(path).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header().unwrap();
        wr.write_image_data(&data).unwrap();
        wr.finish().unwrap();
    }

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ocaso-fotos-{tag}-{}-{}", std::process::id(), crate::util::stamp()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_time_comes_from_the_name() {
        assert_eq!(taken_ms("photo-1766000000123-4120-7.png"), Some(1766000000123));
        assert_eq!(taken_ms("photo-12-4120-7.png"), None);
        assert_eq!(taken_ms("captura.png"), None);
        assert_eq!(taken_ms("photo-1766000000123.png"), None);
    }

    #[test]
    fn a_small_copy_keeps_proportions_and_colours() {
        let d = temp("mini");
        let src = d.join("photo-1766000000123-1-1.png");
        // left half red, right half blue
        write_png(&src, 1000, 500, |x, _| if x < 500 { [255, 0, 0] } else { [0, 0, 255] });
        assert_eq!(png_size(&src), Some((1000, 500)));
        let bytes = thumbnail_png(&src, 400).unwrap();
        let mut r = png::Decoder::new(std::io::Cursor::new(&bytes)).read_info().unwrap();
        let mut buf = vec![0; r.output_buffer_size().unwrap()];
        let info = r.next_frame(&mut buf).unwrap();
        assert_eq!((info.width, info.height), (400, 200));
        assert_eq!(&buf[0..3], &[255, 0, 0]);
        let last = ((200 - 1) * 400 + 399) as usize * 3;
        assert_eq!(&buf[last..last + 3], &[0, 0, 255]);
        // a picture narrower than the copy stays as wide as it is
        let small = d.join("small.png");
        write_png(&small, 120, 80, |_, _| [10, 20, 30]);
        let b = thumbnail_png(&small, 400).unwrap();
        assert_eq!(png::Decoder::new(std::io::Cursor::new(&b)).read_info().unwrap().info().width, 120);
        // the cache serves the same bytes the second time, and a file that is not a PNG is refused
        let cache = d.join("cache");
        let a = cached_thumbnail(&cache, &src, 400).unwrap();
        assert_eq!(a, cached_thumbnail(&cache, &src, 400).unwrap());
        assert_eq!(fs::read_dir(&cache).unwrap().count(), 1);
        fs::write(d.join("roto.png"), b"no soy un png").unwrap();
        assert!(thumbnail_png(&d.join("roto.png"), 400).is_err());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn photos_are_listed_per_port_and_only_theirs_are_accepted() {
        let d = temp("lista");
        let root = d.join("VODKA");
        fs::create_dir_all(root.join("shader-replace")).unwrap();
        fs::write(root.join("vodka.exe"), b"").unwrap();
        let paths = Paths::new(&root.to_string_lossy()).unwrap();
        let shots = screenshots_dir(&paths, Profile::Main);
        fs::create_dir_all(&shots).unwrap();
        write_png(&shots.join("photo-1766000000000-1-1.png"), 8, 4, |_, _| [1, 2, 3]);
        write_png(&shots.join("photo-1766000100000-1-2.png"), 8, 4, |_, _| [1, 2, 3]);
        fs::write(shots.join("notas.txt"), b"x").unwrap();
        let ports: Vec<PortRef> = vec![("v1".into(), "VODKA 0.7.7".into(), root.clone())];
        let g = gallery(&ports, None, None);
        assert_eq!(g.photos.len(), 2);
        assert_eq!(g.photos[0].name, "photo-1766000100000-1-2.png", "newest first");
        assert_eq!((g.photos[0].width, g.photos[0].height), (8, 4));
        // historia with photos, and sandbox shown (empty) so the player knows where they would go
        assert_eq!(g.places.len(), 2);
        assert!(g.places[0].exists && g.places[0].count == 2 && !g.places[1].exists);
        assert!(gallery(&ports, None, Some("sandbox")).photos.is_empty());
        assert!(gallery(&ports, Some("otro"), None).photos.is_empty());
        // only PNGs inside a screenshots folder of a port go through
        assert!(checked_photo(&ports, &g.photos[0].path).is_ok());
        assert!(checked_photo(&ports, &shots.join("notas.txt").to_string_lossy()).is_err());
        let outside = d.join("fuera.png");
        write_png(&outside, 2, 2, |_, _| [0, 0, 0]);
        assert!(checked_photo(&ports, &outside.to_string_lossy()).is_err());
        assert!(checked_photo(&ports, &shots.join("..").join("..").join("..").join("fuera.png").to_string_lossy()).is_err());
        let _ = fs::remove_dir_all(&d);
    }

    /// The real Recycle Bin: the file goes and nothing is left behind.
    #[test]
    #[cfg(windows)]
    #[ignore = "leaves a 2x2 test picture in the real Recycle Bin"]
    fn a_photo_goes_to_the_recycle_bin() {
        let d = temp("papelera");
        let f = d.join("photo-1766000000000-1-9.png");
        write_png(&f, 2, 2, |_, _| [0, 0, 0]);
        to_recycle_bin(&f).unwrap();
        assert!(!f.exists());
        let _ = fs::remove_dir_all(&d);
    }
}
