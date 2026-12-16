// Development preview only (see preview.ts): example answers of shaders.rs and vodka_diag.rs, as
// they come back on a PC with VODKA 0.7.5 (open the preview with ?vodka). Never in the real build.

const vodka = () => new URLSearchParams(location.search).has("vodka");

const pack = {
  dir: "D:\\VODKA\\shader-replace", exists: true, found: 181, expected: 182, missing: ["2dc364df5d3278b8.compute.tuavs"], orphan_sidecars: [],
  foreign: [], foreign_dxil: 0, victory_marker: false, retired: [], fingerprint: null, verdict: "incompleto", installed_version: "v0.7.5",
};
const cache = {
  dir: "D:\\VODKA\\cache", exists: true, deep: false,
  shaders: { files: 25689, bytes: 3_412_000_000, formats: { VSH5: 1990, VSH4: 10 }, read: 2000, damaged: ["shaders/ab/" + "3".repeat(62)], leftovers: 2 },
  blobs: { files: 41230, bytes: 5_120_000_000, checked: 2000, damaged: [], leftovers: 0 },
  warm: [{ name: "warm-manifest-v2-5d1c.bin", records: 40211, ok: true }], old_warm: 1, created_ok: [["created-pipelines.bin", true]], drawn_listed: 38800,
  dstorage_bytes: 9_800_000_000, images_bytes: 1_100_000_000, total_bytes: 19_600_000_000, reusable: true,
};
const prepState = {
  mode: "full", done: 25689, total: 25689, scanning: false, files: 1210, unique: 25689, limit: null, summary: true, prepared: 25680, cached: 25000,
  translated: 680, pipelines: 4021, skipped: 9, skipped_reasons: [{ count: 7, reason: "unsupported opcode v_mad_u##", examples: "0a1b2c3d4e5f6a7b, 1b2c3d4e5f6a7b8c, ..." }, { count: 2, reason: "bad shader", examples: "ffeeddccbbaa9988" }],
  wall_ms: 412345, cache_dir: "D:\\VODKA\\cache\\shaders", cache_errors: 0, failed_pipelines: 0, unsupported_mesh: 0, malformed: false, old_runtime: false, elapsed_ms: 413000, last_line: "",
};
const finding = (id: string, severity: string, cause: string, fixes: string[], evidence: string[], page: string | null) => ({ id, severity, cause, fixes, evidence, page });
const diagnosis = {
  vodka: true, log_found: true, log_modified: "2026-12-15 21:40", crash_count: 2,
  crash: { unix: 1797360000, pid: 5280, text: "larp: Windows commit limit reached while committing 65536 bytes of physical pages: (os error 1455).\n  title said: streaming: waiting for archive" },
  findings: [
    finding("commit", "fail", "Windows se quedó sin memoria virtual: el archivo de paginación no dio para más (error 1455).",
      ["Deja el archivo de paginación de Windows en «administrado por el sistema», con 20 GB libres en su disco.", "Cierra los programas que gastan memoria (navegador, otros juegos) antes de jugar.", "Reinicia Windows antes de volver a jugar."],
      ["larp: Windows commit limit reached while committing 65536 bytes of physical pages: (os error 1455)."], "rendimiento"),
    finding("tele_commit", "warn", "Durante la partida a Windows le quedaron solo 600 MB de memoria comprometida libre.", ["Deja el archivo de paginación de Windows en «administrado por el sistema», con 20 GB libres en su disco."], [], "rendimiento"),
  ],
  telemetry: { samples: 41, last_ram_mb: 11800, last_committed_mb: 17900, last_pc_ram_free_mb: 700, last_pc_commit_free_mb: 600, max_ram_mb: 11800, max_committed_mb: 17900, min_pc_ram_free_mb: 700, min_pc_commit_free_mb: 600, card_mb: 7300, budget_mb: 7600 },
  memory: { ram_mb: 31864, ram_free_mb: 12294, commit_limit_mb: 40960, commit_used_mb: 31927, pagefile: "fijo, hasta 8 GB", pagefile_mb: 9096, gpus: [["NVIDIA GeForce RTX 5070 Laptop GPU", 8151, 1200]], cache_free_mb: 180000, system_free_mb: 60000 },
  memory_findings: [
    finding("pagefile_small", "fail", "El archivo de paginación tiene un tamaño fijo de 8 GB: el juego y el compilador de shaders pueden quedarse sin memoria.", ["Deja el archivo de paginación de Windows en «administrado por el sistema», con 20 GB libres en su disco."], [], null),
    finding("vram_8", "info", "NVIDIA GeForce RTX 5070 Laptop GPU tiene 8 GB de memoria de vídeo: con 8 GB, VODKA recomienda la consola Series S.", ["Prueba una partida con la consola Series S, que pide menos a la gráfica."], [], "graficos"),
  ],
};

export const vodkaToolsPreview: Record<string, (a: Record<string, unknown>) => unknown> = {
  vodka_shader_status: () => (vodka() ? { vodka: true, version: "v0.7.5", pack_version: "v0.7.5", pack, cache, preparing: false, game_running: false } : { vodka: false, version: "", pack_version: "v0.7.5", pack: { ...pack, verdict: "" }, cache: { ...cache, exists: false }, preparing: false, game_running: false }),
  vodka_shader_prepare: (a) => new Promise((res) => window.setTimeout(() => res({ ok: true, outcome: "con_saltados", exit_code: 0, state: { ...prepState, mode: a.mode }, log: "D:\\VODKA\\logs\\prepare-shaders.log" }), 1500)),
  vodka_shader_cancel: () => true,
  vodka_shader_repair: () => ({ replaced: ["2dc364df5d3278b8.compute.tuavs"], moved: [], kept_in: "D:\\VODKA\\enhanced\\shader-replace-apartados\\20261215-214000" }),
  vodka_diagnosis: () => (vodka() ? diagnosis : { ...diagnosis, vodka: false }),
  vodka_settings_compare: () => ({
    from_name: "LarpCity v1.3.0", to_name: "VODKA",
    moves: [
      { key: "frame_rate", from: "40", to: "60", status: "copiar" }, { key: "upscaler", from: "dlss", to: "dlss", status: "igual" },
      { key: "upscaler_mode", from: "quality", to: "performance", status: "copiar" }, { key: "frame_generator", from: "dittosr", to: "dlss", status: "no_valido" },
      { key: "hud_scale", from: "125%", to: "", status: "no_existe" },
    ],
    only_target: ["frame_warp", "neural_rendering", "rain_fix"],
  }),
  vodka_settings_migrate: (a) => (a.keys as string[]).length,
};
