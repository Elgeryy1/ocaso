//! Hand the shader cache to a friend with the same graphics card. Exporting only reads
//! Larp\cache. Importing is refused unless the larp build and the graphics card model match;
//! the pipeline store also needs the same driver. It never overwrites or deletes a file of the
//! target cache: translated shaders are added where missing, and the pipeline store is taken only
//! when the target has none.

use crate::util::{ensure_not_running, err, stamp, Paths, Res};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// The parts worth carrying: translated shaders (any card with this larp build) and the driver's
/// pipeline store (same card and driver). images and dstorage are rebuilt quickly from the game.
pub const PARTS: [&str; 2] = ["shaders", "pipelines"];
const MANIFEST: &str = "ocaso-cache.json";
/// The summary file name used before the launcher was renamed: still read on import.
const LEGACY_MANIFEST: &str = "gta6-enhanced-cache.json";

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Manifest {
    pub format: u32,
    pub created: String,
    pub larp_build: String,
    pub larp_version: String,
    pub gpu: String,
    pub driver: String,
    pub pipelines_listed: u64,
    pub parts: Vec<String>,
    pub files: u64,
    pub bytes: u64,
}

#[derive(Serialize, Clone)]
pub struct Progress {
    pub phase: String,
    pub done: u64,
    pub total: u64,
}

fn gpu_now() -> (String, String) {
    let hw = crate::system::hardware();
    let g = hw.gpus.iter().find(|g| g.name.to_ascii_uppercase().contains("NVIDIA")).or(hw.gpus.first());
    g.map(|g| (g.name.clone(), g.driver.clone())).unwrap_or_default()
}

fn walk(dir: &Path, base: &Path, out: &mut Vec<(String, u64)>) -> Res<()> {
    for e in fs::read_dir(dir).map_err(err("leer la caché"))? {
        let e = e.map_err(err("leer la caché"))?;
        let ft = e.file_type().map_err(err("leer la caché"))?;
        let p = e.path();
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            walk(&p, base, out)?;
        } else if !p.to_string_lossy().ends_with(".part") {
            let rel = p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
            out.push((rel, e.metadata().map(|m| m.len()).unwrap_or(0)));
        }
    }
    Ok(())
}

/// Copies through a .part name, so an interrupted copy never leaves a half file under the real name.
fn copy_file(from: &Path, to: &Path) -> Res<u64> {
    if let Some(p) = to.parent() {
        fs::create_dir_all(p).map_err(err("crear una carpeta"))?;
    }
    let tmp = PathBuf::from(format!("{}.part", to.display()));
    let n = fs::copy(from, &tmp).map_err(err("copiar un archivo de la caché"))?;
    fs::rename(&tmp, to).map_err(err("cerrar un archivo copiado"))?;
    Ok(n)
}

/// Canonical form even for a path that does not exist yet (its nearest existing folder decides).
fn norm(p: &Path) -> PathBuf {
    let mut cur = p.to_path_buf();
    let mut tail = vec![];
    while !cur.exists() {
        match (cur.file_name().map(|n| n.to_owned()), cur.parent().map(|x| x.to_path_buf())) {
            (Some(n), Some(par)) => {
                tail.push(n);
                cur = par;
            }
            _ => break,
        }
    }
    let mut base = fs::canonicalize(&cur).unwrap_or(cur);
    for n in tail.into_iter().rev() {
        base.push(n);
    }
    base
}

fn inside(child: &Path, parent: &Path) -> bool {
    norm(child).starts_with(norm(parent))
}

/// Writes <dest>\cache-larp-<version>-<stamp>\{shaders,pipelines,manifest}. Reads Larp\cache only.
pub fn export(paths: &Paths, dest: &Path, progress: impl Fn(Progress)) -> Res<String> {
    ensure_not_running("exportar la caché")?;
    let cache = paths.cache();
    if inside(dest, &paths.root) {
        return Err("elige una carpeta fuera de la de LarpCity, por ejemplo un USB o Descargas".into());
    }
    let mut files = vec![];
    let mut parts = vec![];
    for part in PARTS {
        let d = cache.join(part);
        if d.is_dir() {
            walk(&d, &cache, &mut files)?;
            parts.push(part.to_string());
        }
    }
    if files.is_empty() {
        return Err("tu caché está vacía: juega una vez antes de exportarla".into());
    }
    let total: u64 = files.iter().map(|f| f.1).sum();
    let (line, _) = crate::system::build_info(paths);
    let (gpu, driver) = gpu_now();
    let out = dest.join(format!("cache-larp-{}-{}", crate::system::version_of(&line), stamp()));
    fs::create_dir_all(&out).map_err(err("crear la carpeta de la exportación"))?;
    let mut done = 0;
    let mut last = 0;
    for (rel, _) in &files {
        done += copy_file(&cache.join(rel), &out.join(rel))?;
        if done - last > 64 << 20 {
            last = done;
            progress(Progress { phase: "exportar".into(), done, total });
        }
    }
    let m = Manifest {
        format: 1,
        created: chrono::Local::now().format("%d/%m/%Y %H:%M").to_string(),
        larp_build: line.clone(),
        larp_version: crate::system::version_of(&line),
        gpu,
        driver,
        pipelines_listed: crate::system::pipeline_count(paths),
        parts,
        files: files.len() as u64,
        bytes: total,
    };
    fs::write(out.join(MANIFEST), serde_json::to_string_pretty(&m).unwrap()).map_err(err("escribir el resumen"))?;
    progress(Progress { phase: "exportar".into(), done: total, total });
    Ok(out.to_string_lossy().into_owned())
}

#[derive(Serialize)]
pub struct ImportPreview {
    pub manifest: Manifest,
    pub same_build: bool,
    pub same_gpu: bool,
    pub same_driver: bool,
    pub my_gpu: String,
    pub my_driver: String,
    pub my_build: String,
    /// The target already has its own pipeline store, which is kept: the imported one is skipped.
    pub has_pipelines: bool,
    pub shader_files_here: u64,
    /// Set when this PC cannot use the cache: nothing would be imported.
    pub refused: Option<String>,
}

fn read_manifest(folder: &Path) -> Res<Manifest> {
    let text = fs::read_to_string(folder.join(MANIFEST))
        .or_else(|_| fs::read_to_string(folder.join(LEGACY_MANIFEST)))
        .map_err(|_| "esa carpeta no es una caché exportada con Ocaso (falta su resumen)".to_string())?;
    let m: Manifest = serde_json::from_str(&text).map_err(err("leer el resumen de la caché"))?;
    if m.format != 1 || m.parts.iter().any(|p| !PARTS.contains(&p.as_str())) {
        return Err("el resumen de la caché no es válido".into());
    }
    Ok(m)
}

fn dir_has_files(d: &Path) -> bool {
    crate::util::count_files(d) > 0
}

pub fn inspect(paths: &Paths, folder: &Path) -> Res<ImportPreview> {
    let manifest = read_manifest(folder)?;
    let (line, _) = crate::system::build_info(paths);
    let (gpu, driver) = gpu_now();
    let mut pv = ImportPreview {
        same_build: !manifest.larp_build.is_empty() && manifest.larp_build == line,
        same_gpu: !gpu.is_empty() && manifest.gpu == gpu,
        same_driver: !driver.is_empty() && manifest.driver == driver,
        my_gpu: gpu,
        my_driver: driver,
        my_build: line,
        has_pipelines: dir_has_files(&paths.cache().join("pipelines")),
        shader_files_here: crate::util::count_files(&paths.cache().join("shaders")),
        manifest,
        refused: None,
    };
    pv.refused = refusal(&pv);
    Ok(pv)
}

/// Why an import is refused, or None when the cache fits this PC.
pub fn refusal(pv: &ImportPreview) -> Option<String> {
    if !pv.same_build {
        return Some(format!(
            "la caché es de otra versión de LarpCity ({}; aquí {}): la tendría que rehacer igualmente",
            if pv.manifest.larp_build.is_empty() { "sin versión" } else { &pv.manifest.larp_build },
            if pv.my_build.is_empty() { "sin versión" } else { &pv.my_build }
        ));
    }
    if !pv.same_gpu {
        return Some(format!(
            "la caché es de otra gráfica ({}; aquí {}): solo sirve en el mismo modelo",
            if pv.manifest.gpu.is_empty() { "sin datos" } else { &pv.manifest.gpu },
            if pv.my_gpu.is_empty() { "no detectada" } else { &pv.my_gpu }
        ));
    }
    None
}

/// Adds the exported cache to Larp\cache without replacing anything already there.
pub fn import(paths: &Paths, folder: &Path, progress: impl Fn(Progress)) -> Res<String> {
    ensure_not_running("importar la caché")?;
    let pv = inspect(paths, folder)?;
    if let Some(why) = refusal(&pv) {
        return Err(format!("no se importa nada: {why}"));
    }
    let m = pv.manifest.clone();
    let cache = paths.cache();
    if inside(folder, &cache) {
        return Err("esa carpeta está dentro de tu propia caché".into());
    }
    fs::create_dir_all(&cache).map_err(err("crear Larp\\cache"))?;
    let mut shader_files = vec![];
    if m.parts.iter().any(|p| p == "shaders") && folder.join("shaders").is_dir() {
        walk(&folder.join("shaders"), folder, &mut shader_files)?;
    }
    let has_pipes = m.parts.iter().any(|p| p == "pipelines") && folder.join("pipelines").is_dir();
    let take_pipes = has_pipes && pv.same_driver && !dir_has_files(&cache.join("pipelines"));
    let mut pipe_files = vec![];
    if take_pipes {
        walk(&folder.join("pipelines"), folder, &mut pipe_files)?;
    }
    let total: u64 = shader_files.iter().chain(pipe_files.iter()).map(|f| f.1).sum();
    let (mut done, mut last, mut added, mut kept) = (0u64, 0u64, 0u64, 0u64);
    let mut tick = |n: u64, done: &mut u64| {
        *done += n;
        if *done - last > 64 << 20 {
            last = *done;
            progress(Progress { phase: "importar".into(), done: *done, total });
        }
    };
    for (rel, size) in &shader_files {
        let to = cache.join(rel);
        if to.exists() {
            kept += 1; // never overwritten
            tick(*size, &mut done);
            continue;
        }
        let n = copy_file(&folder.join(rel), &to)?;
        added += 1;
        tick(n, &mut done);
    }
    let mut pipes = String::from("tus pipelines no se han tocado");
    if take_pipes {
        // Into a side folder first, then one rename: larp never sees half a pipeline store.
        let side = cache.join(format!("pipelines.importing-{}", stamp()));
        for (rel, _) in &pipe_files {
            let inner = rel.strip_prefix("pipelines/").unwrap_or(rel);
            let n = copy_file(&folder.join(rel), &side.join(inner))?;
            tick(n, &mut done);
        }
        let target = cache.join("pipelines");
        if target.exists() {
            fs::remove_dir(&target).map_err(err("preparar la carpeta de pipelines (estaba vacía)"))?;
        }
        fs::rename(&side, &target).map_err(err("colocar los pipelines"))?;
        pipes = format!("pipelines importados ({} archivos)", pipe_files.len());
    } else if has_pipes && !pv.same_driver {
        pipes = format!(
            "pipelines sin importar: son del driver {} y aquí tienes el {}. Instala ese driver y vuelve a importar, o deja que el juego los compile",
            m.driver, pv.my_driver
        );
    } else if has_pipes {
        pipes = "tu caché ya tenía pipelines propios y se han dejado tal cual".into();
    }
    progress(Progress { phase: "importar".into(), done: total, total });
    Ok(format!("{added} shaders añadidos, {kept} ya estaban y no se han tocado; {pipes}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake(base: &Path, name: &str) -> Paths {
        let r = base.join(name);
        fs::create_dir_all(r.join("bin")).unwrap();
        fs::create_dir_all(r.join("cache")).unwrap();
        fs::write(r.join("bin").join("larp.exe"), b"").unwrap();
        fs::write(r.join("BUILD.txt"), "LarpCity v1.3.0 NVIDIA\r\n").unwrap();
        Paths::new(&r.to_string_lossy()).unwrap()
    }

    #[test]
    fn export_then_import_never_overwrites() {
        let base = std::env::temp_dir().join(format!("g6e-cache-{}", stamp()));
        let a = fake(&base, "a");
        let b = fake(&base, "b");
        for (rel, body) in [("shaders/00/x.bin", "A-x"), ("shaders/01/y.bin", "A-y"), ("pipelines/created-pipelines.bin", "A-p")] {
            let p = a.cache().join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, body).unwrap();
        }
        fs::create_dir_all(b.cache().join("shaders/00")).unwrap();
        fs::write(b.cache().join("shaders/00/x.bin"), "B-x").unwrap();
        let before: Vec<_> = ["shaders/00/x.bin", "shaders/01/y.bin"].iter().map(|r| fs::read(a.cache().join(r)).unwrap()).collect();

        let usb = base.join("usb");
        fs::create_dir_all(&usb).unwrap();
        assert!(export(&a, &a.root.join("dentro"), |_| {}).is_err());
        let out = PathBuf::from(export(&a, &usb, |_| {}).unwrap());
        let after: Vec<_> = ["shaders/00/x.bin", "shaders/01/y.bin"].iter().map(|r| fs::read(a.cache().join(r)).unwrap()).collect();
        assert_eq!(before, after);

        let pv = inspect(&b, &out).unwrap();
        assert_eq!(pv.manifest.files, 3);
        assert!(pv.same_build && !pv.has_pipelines);
        let msg = import(&b, &out, |_| {}).unwrap();
        assert!(msg.starts_with("1 shaders añadidos, 1 ya estaban"), "{msg}");
        assert_eq!(fs::read_to_string(b.cache().join("shaders/00/x.bin")).unwrap(), "B-x");
        assert_eq!(fs::read_to_string(b.cache().join("shaders/01/y.bin")).unwrap(), "A-y");
        assert_eq!(fs::read_to_string(b.cache().join("pipelines/created-pipelines.bin")).unwrap(), "A-p");

        // A second import keeps the pipelines that are now there.
        fs::write(b.cache().join("pipelines/created-pipelines.bin"), "B-p").unwrap();
        let msg = import(&b, &out, |_| {}).unwrap();
        assert!(msg.contains("ya tenía pipelines"), "{msg}");
        assert_eq!(fs::read_to_string(b.cache().join("pipelines/created-pipelines.bin")).unwrap(), "B-p");

        // Another card or another larp build: nothing is imported.
        let other = base.join("otra");
        crate::util::copy_dir(&out, &other).unwrap();
        let mut man = read_manifest(&other).unwrap();
        man.gpu = "AMD Radeon RX 9070".into();
        fs::write(other.join(MANIFEST), serde_json::to_string(&man).unwrap()).unwrap();
        let c = fake(&base, "c");
        let e = import(&c, &other, |_| {}).unwrap_err();
        assert!(e.contains("otra gráfica"), "{e}");
        assert_eq!(crate::util::count_files(&c.cache()), 0);
        man.gpu = pv.my_gpu.clone();
        man.larp_build = "LarpCity v1.2.4".into();
        fs::write(other.join(MANIFEST), serde_json::to_string(&man).unwrap()).unwrap();
        assert!(import(&c, &other, |_| {}).unwrap_err().contains("otra versión"));
        // Same card, other driver: shaders yes, pipelines no.
        man.larp_build = pv.my_build.clone();
        man.driver = "1.2.3".into();
        fs::write(other.join(MANIFEST), serde_json::to_string(&man).unwrap()).unwrap();
        let msg = import(&c, &other, |_| {}).unwrap();
        assert!(msg.contains("2 shaders añadidos") && msg.contains("pipelines sin importar"), "{msg}");
        assert!(!c.cache().join("pipelines").exists());
        let _ = fs::remove_dir_all(&base);
    }
}

/// The real cache, read only: export to OCASO_TEST_DIR, check it fits this PC, import it into an
/// empty fake install there, and compare. Run with --ignored; needs OCASO_ROOT.
#[cfg(test)]
mod real_cache {
    use super::*;

    #[test]
    #[ignore]
    fn export_inspect_import_real() {
        let real = Paths::new(&std::env::var("OCASO_ROOT").unwrap()).unwrap();
        let base = PathBuf::from(std::env::var("OCASO_TEST_DIR").unwrap()).join(format!("cache-{}", stamp()));
        fs::create_dir_all(&base).unwrap();
        let before = crate::util::count_files(&real.cache().join("pipelines")) + crate::util::count_files(&real.cache().join("shaders"));
        let t = std::time::Instant::now();
        let out = PathBuf::from(export(&real, &base, |_| {}).unwrap());
        println!("export {:?} in {:.0}s", out, t.elapsed().as_secs_f64());
        let pv = inspect(&real, &out).unwrap();
        println!("manifest gpu={:?} driver={:?} build={:?} files={} bytes={} listed={}", pv.manifest.gpu, pv.manifest.driver, pv.manifest.larp_build, pv.manifest.files, pv.manifest.bytes, pv.manifest.pipelines_listed);
        println!("same build {} gpu {} driver {}, refused {:?}, has_pipelines {}", pv.same_build, pv.same_gpu, pv.same_driver, pv.refused, pv.has_pipelines);
        assert!(pv.refused.is_none());
        // Import into the real one: everything already there, nothing written.
        let msg = import(&real, &out, |_| {}).unwrap();
        println!("into my own cache: {msg}");
        assert!(msg.starts_with("0 shaders añadidos"));
        // Into an empty install with the same larp build.
        let friend = base.join("amigo");
        fs::create_dir_all(friend.join("bin")).unwrap();
        fs::create_dir_all(friend.join("cache")).unwrap();
        fs::write(friend.join("bin").join("larp.exe"), b"").unwrap();
        fs::copy(real.root.join("BUILD.txt"), friend.join("BUILD.txt")).unwrap();
        let fp = Paths::new(&friend.to_string_lossy()).unwrap();
        let t = std::time::Instant::now();
        let msg = import(&fp, &out, |_| {}).unwrap();
        println!("into the friend's: {msg} in {:.0}s", t.elapsed().as_secs_f64());
        let after = crate::util::count_files(&real.cache().join("pipelines")) + crate::util::count_files(&real.cache().join("shaders"));
        assert_eq!(before, after);
        assert_eq!(crate::util::count_files(&fp.cache()), pv.manifest.files);
        fs::remove_dir_all(&base).unwrap();
        println!("ok, test copies removed");
    }
}
