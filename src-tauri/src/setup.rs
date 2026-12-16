//! LarpCity's first setup, done by Ocaso: the steps of the package's README and
//! docs/setup-and-quickstart.md, so nobody has to run configure.cmd or an admin PowerShell.
//!
//!   1. The game folder (configure.cmd): written to game-dir.txt after checking the folder.
//!   2. NVIDIA's shader heap (larp.exe nv-profile): 2048 MiB with 12 GB of VRAM or more, 1024 MiB
//!      below. Read without admin rights; set with Windows' own permission prompt.
//!   3. Series S or X: the app picks it from the card's memory (recommend.ts).
//!
//! The optional Defender exclusion of the package is left out on purpose.

use crate::util::{decode_text, err, hidden_command, LauncherConfig, Paths, Res, TITLE_EXE};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

/// data\ttdb\graphics\ttdb_graphics.ttpf in a complete game folder (setup-and-quickstart.md).
const TTDB: &str = r"data\ttdb\graphics\ttdb_graphics.ttpf";
const TTDB_SIZE: u64 = 34_411_776;

#[derive(Serialize, Clone)]
pub struct GameCheck {
    pub dir: String,
    /// Can be used: the exe, the .rpf archives and the ttdb file are there.
    pub ok: bool,
    /// Why it can't be used.
    pub problems: Vec<String>,
    /// Worth knowing, but not a reason to stop.
    pub notes: Vec<String>,
}

/// Checks a game folder the way LarpCity's guide describes a complete one.
pub fn check_game(dir: &Path) -> GameCheck {
    let mut c = GameCheck { dir: dir.to_string_lossy().into_owned(), ok: false, problems: vec![], notes: vec![] };
    if !dir.join(TITLE_EXE).is_file() {
        c.problems.push(format!("no está {TITLE_EXE}: elige la carpeta que lo tiene dentro"));
        return c;
    }
    let rpf = fs::read_dir(dir)
        .map(|r| r.flatten().filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("rpf"))).count())
        .unwrap_or(0);
    if rpf == 0 {
        c.problems.push("no hay archivos .rpf (appdata0.rpf, common.rpf, levels.rpf...): la copia del juego está incompleta".into());
    }
    match fs::metadata(dir.join(TTDB)) {
        Ok(m) if m.len() == TTDB_SIZE => {}
        Ok(m) => c.notes.push(format!("ttdb_graphics.ttpf mide {} bytes y LarpCity espera {TTDB_SIZE}: si el juego no arranca, puede ser otra versión", m.len())),
        Err(_) => c.problems.push(format!("falta {TTDB}: la copia del juego está incompleta")),
    }
    c.ok = c.problems.is_empty();
    c
}

fn clean(dir: &str) -> PathBuf {
    PathBuf::from(dir.trim().trim_matches('"'))
}

fn canonical(dir: &Path) -> PathBuf {
    fs::canonicalize(dir)
        .map(|d| {
            let s = d.to_string_lossy().into_owned();
            PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(&s).to_string())
        })
        .unwrap_or_else(|_| dir.to_path_buf())
}

/// The game folder a LarpCity folder points to, if it has a game-dir.txt.
pub fn game_dir_of(root: &Path) -> Option<PathBuf> {
    let raw = fs::read(root.join("game-dir.txt")).ok()?;
    let line = decode_text(&raw).lines().next().unwrap_or("").trim().trim_matches('"').to_string();
    (!line.is_empty()).then(|| PathBuf::from(line))
}

/// Writes game-dir.txt the way configure.cmd does (UTF-8 with BOM, one line) after checking the
/// folder. An existing game-dir.txt is backed up first.
pub fn write_game_dir(root: &Path, dir: &str) -> Res<String> {
    let dir = canonical(&clean(dir));
    let c = check_game(&dir);
    if !c.ok {
        return Err(format!("{}: {}", dir.display(), c.problems.join("; ")));
    }
    let file = root.join("game-dir.txt");
    if file.is_file() {
        if let Ok(paths) = Paths::new(&root.to_string_lossy()) {
            crate::util::backup_file(&paths, &file, "game-dir")?;
        }
    }
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(format!("{}\r\n", dir.display()).as_bytes());
    fs::write(&file, bytes).map_err(err("escribir game-dir.txt"))?;
    Ok(dir.to_string_lossy().into_owned())
}

#[derive(Serialize, Clone, Default)]
pub struct Heap {
    /// An NVIDIA card was found; without one there is nothing to set.
    pub nvidia: bool,
    pub vram_mb: u32,
    /// What larp.exe nv-profile reports now; None when it could not tell.
    pub current_mb: Option<u32>,
    pub recommended_mb: u32,
    pub ok: bool,
}

/// "larp.exe: profile "larp", shader heap 2048 MiB (0x80000000)" -> 2048
fn parse_heap(out: &str) -> Option<u32> {
    let at = out.find("shader heap")?;
    out[at + "shader heap".len()..].split_whitespace().next()?.parse().ok()
}

/// LarpCity's table: 2048 MiB for 12 GB cards and up, 1024 MiB for 8 to 10 GB.
pub fn recommended_heap(vram_mb: u32) -> u32 {
    if vram_mb >= 11 * 1024 {
        2048
    } else {
        1024
    }
}

pub fn heap(larp_exe: &Path) -> Heap {
    let hw = crate::system::hardware();
    let vram_mb = hw.gpus.iter().map(|g| g.vram_mb).max().unwrap_or(0);
    let mut h = Heap { nvidia: hw.nvidia, vram_mb, recommended_mb: recommended_heap(vram_mb), ..Default::default() };
    if !h.nvidia {
        h.ok = true;
        return h;
    }
    if let Ok(out) = hidden_command(larp_exe).arg("nv-profile").output() {
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        h.current_mb = parse_heap(&text);
    }
    h.ok = h.current_mb.is_some_and(|m| m >= h.recommended_mb);
    h
}

/// Runs `larp.exe nv-profile --mb <mb>` as administrator and waits. Windows shows its own
/// permission prompt; the player answers it. Only NVIDIA's driver profile for larp.exe changes.
pub fn set_heap(larp_exe: &Path, mb: u32) -> Res<()> {
    if mb != 1024 && mb != 2048 {
        return Err("LarpCity solo admite 1024 o 2048 MiB".into());
    }
    // The path travels in an environment variable, never inside the script (PowerShell also takes
    // typographic quotes as quotes). `mb` is 1024 or 2048, checked above.
    let cmd = format!("Start-Process -FilePath $env:OCASO_EXE -ArgumentList 'nv-profile','--mb','{mb}' -Verb RunAs -Wait -WindowStyle Hidden");
    let out = hidden_command("powershell").args(["-NoProfile", "-Command", &cmd]).env("OCASO_EXE", larp_exe).output().map_err(err("pedir permisos de administrador"))?;
    if !out.status.success() {
        return Err("no se cambió: Windows no dio permiso de administrador (o se canceló)".into());
    }
    Ok(())
}

#[derive(Serialize)]
pub struct Setup {
    pub id: String,
    pub name: String,
    pub root: String,
    /// The folder game-dir.txt points to, checked; None when there is none yet.
    pub game: Option<GameCheck>,
    /// Game folders Ocaso knows or found, checked, for the player to pick from.
    pub candidates: Vec<GameCheck>,
    pub heap: Heap,
    /// VODKA only: its runtime files still to download (Direct3D 12, DLSS...).
    pub parts_missing: Vec<String>,
    /// VODKA rather than LarpCity.
    pub vodka: bool,
    /// The game folder is set and complete (and, for VODKA, its runtimes are in): it can start.
    pub ready: bool,
}

/// Where the setup stands for a LarpCity port. `search` also walks the disks for the game.
pub fn state(cfg: &LauncherConfig, id: &str, search: bool) -> Res<Setup> {
    let p = cfg.ports.iter().find(|p| p.id == id).ok_or("ese port ya no está en la lista")?;
    if !matches!(p.kind.as_str(), "larpcity" | "vodka") {
        return Err(format!("{} se configura con su propio menú", p.name));
    }
    let root = PathBuf::from(&p.root);
    let vodka = p.kind == "vodka";
    let exe = if vodka { root.join("vodka.exe") } else { root.join("bin").join("larp.exe") };
    if !exe.is_file() {
        return Err(format!("no encuentro {} en {}", if vodka { "vodka.exe" } else { "bin\\larp.exe" }, p.root));
    }
    let game = game_dir_of(&root).map(|d| check_game(&d));
    // The game folders the other ports already use come first: it is the same game.
    let mut dirs: Vec<PathBuf> = vec![];
    for q in cfg.ports.iter().filter(|q| q.id != id) {
        let d = if matches!(q.kind.as_str(), "larpcity" | "vodka") { game_dir_of(Path::new(&q.root)) } else { (!q.game_dir.is_empty()).then(|| PathBuf::from(&q.game_dir)) };
        dirs.extend(d);
    }
    if search {
        dirs.extend(crate::ports::find_game().into_iter().map(PathBuf::from));
    }
    let mut seen: Vec<String> = game.iter().map(|g| g.dir.to_lowercase()).collect();
    let mut candidates = vec![];
    for d in dirs {
        let key = canonical(&d).to_string_lossy().to_lowercase();
        if seen.contains(&key) || !d.join(TITLE_EXE).is_file() {
            continue;
        }
        seen.push(key);
        candidates.push(check_game(&canonical(&d)));
    }
    // VODKA sets NVIDIA's profile for vodka.exe itself before each game (vodka::nvprofile).
    let heap = if vodka { let hw = crate::system::hardware(); Heap { nvidia: hw.nvidia, ok: true, ..Default::default() } } else { heap(&exe) };
    let parts_missing: Vec<String> = if vodka { crate::vodka::missing(&root).iter().map(|p| p.title.to_string()).collect() } else { vec![] };
    let ready = game.as_ref().is_some_and(|g| g.ok) && parts_missing.is_empty();
    Ok(Setup { id: p.id.clone(), name: p.name.clone(), root: p.root.clone(), game, candidates, heap, parts_missing, vodka, ready })
}

/// For a LarpCity Ocaso has just installed: point it at the game the active LarpCity uses (the
/// same game, already checked by the player) and bring the player's own controls.ini, so the new
/// one starts configured. Returns what it did, in plain words.
pub fn carry_over(cfg: &LauncherConfig, new_root: &Path) -> Vec<String> {
    let mut done = vec![];
    let Some(old) = cfg.ports.iter().find(|p| p.id == cfg.active_port && matches!(p.kind.as_str(), "larpcity" | "vodka")) else { return done };
    let old_root = PathBuf::from(&old.root);
    if game_dir_of(new_root).is_none() {
        if let Some(d) = game_dir_of(&old_root).filter(|d| check_game(d).ok) {
            if let Ok(d) = write_game_dir(new_root, &d.to_string_lossy()) {
                done.push(format!("usa el mismo juego que {} ({d})", old.name));
            }
        }
    }
    // controls.ini is LarpCity's format; VODKA keeps its own keys.
    let (from, to) = (old_root.join("controls.ini"), new_root.join("controls.ini"));
    if crate::util::is_larp_root(new_root) && from.is_file() && !to.exists() && fs::copy(&from, &to).is_ok() {
        done.push(format!("trae tus controles de {}", old.name));
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heap_line_is_read() {
        assert_eq!(parse_heap(r#"larp.exe: profile "larp", shader heap 2048 MiB (0x80000000)"#), Some(2048));
        assert_eq!(parse_heap("larp.exe: shader heap 1024 MiB"), Some(1024));
        assert_eq!(parse_heap("no profile"), None);
        assert_eq!(recommended_heap(8 * 1024), 1024);
        assert_eq!(recommended_heap(12 * 1024), 2048);
        assert_eq!(recommended_heap(0), 1024);
    }

    #[test]
    fn game_folder_is_checked_and_written() {
        let t = std::env::temp_dir().join(format!("ocaso-setup-{}", std::process::id()));
        let (game, larp) = (t.join("juego"), t.join("Larp"));
        let _ = fs::remove_dir_all(&t);
        fs::create_dir_all(larp.join("bin")).unwrap();
        fs::create_dir_all(&game).unwrap();
        assert!(!check_game(&game).ok);
        fs::write(game.join(TITLE_EXE), b"x").unwrap();
        let c = check_game(&game);
        assert!(!c.ok && c.problems.len() == 2, "{:?}", c.problems);
        assert!(write_game_dir(&larp, &game.to_string_lossy()).is_err());
        fs::write(game.join("common.rpf"), b"x").unwrap();
        fs::create_dir_all(game.join(r"data\ttdb\graphics")).unwrap();
        fs::write(game.join(TTDB), vec![0u8; TTDB_SIZE as usize]).unwrap();
        assert!(check_game(&game).ok && check_game(&game).notes.is_empty());
        let written = write_game_dir(&larp, &format!("\"{}\"", game.display())).unwrap();
        let raw = fs::read(larp.join("game-dir.txt")).unwrap();
        assert!(raw.starts_with(&[0xEF, 0xBB, 0xBF]) && raw.ends_with(b"\r\n"));
        assert_eq!(game_dir_of(&larp).unwrap(), PathBuf::from(&written));
        let _ = fs::remove_dir_all(&t);
    }

    /// Read-only: the setup of the real LarpCity named by OCASO_ROOT.
    #[test]
    #[ignore = "reads the real LarpCity in OCASO_ROOT"]
    fn real_setup() {
        let root = PathBuf::from(std::env::var("OCASO_ROOT").unwrap());
        let g = game_dir_of(&root).unwrap();
        let c = check_game(&g);
        println!("juego {} ok={} {:?} {:?}", c.dir, c.ok, c.problems, c.notes);
        let h = heap(&root.join("bin").join("larp.exe"));
        println!("nvidia={} vram={} actual={:?} recomendado={} ok={}", h.nvidia, h.vram_mb, h.current_mb, h.recommended_mb, h.ok);
        assert!(c.ok);
    }
}
