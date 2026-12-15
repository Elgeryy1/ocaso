import catalogo from "../tienda/catalogo-3.json";
// Development preview only: lets the UI render in a plain browser (vite dev) for design checks.
// The values are what the backend returned for this PC's real install on 2026-12-09.
// The production build never loads this file (see api.ts).

const slots = [
  { id: "SARC0015", kind: "partida", name: "(Autoguardado) Moses", version: "v270", size: 382416, modified: "09/12/2026 19:42", modified_ts: 1765305720 },
  { id: "Player", kind: "perfil", name: "Player", version: "v78", size: 2012, modified: "09/12/2026 19:40", modified_ts: 1765305600 },
  { id: "SARC0005", kind: "partida", name: "The End of the Road", version: "v4", size: 614464, modified: "30/11/2026 20:30", modified_ts: 1764531000 },
  { id: "SARC0004", kind: "partida", name: "Плавник помощи", version: "v4", size: 353280, modified: "29/11/2026 11:48", modified_ts: 1764413280 },
];
const samples = Array.from({ length: 58 }, (_, i) => ({
  t: `2026-12-09T18:${String(35 + Math.floor(i / 12)).padStart(2, "0")}:${String((i * 5) % 60).padStart(2, "0")}.000Z`,
  fps: i < 3 ? 2 + i : 24 + ((i * 7) % 9), ms: 33, gpu_ms: 0, gpu_busy: 80 + ((i * 3) % 9), draws: 6000,
  vram_used: 5000 + ((i * 37) % 1080), vram_budget: 7123, shared_used: 900,
}));
const settings = [
  { section: "picture", key: "upscaler", value: "default", title: "Upscaler", about: "", values: ["default", "off", "dlss", "fsr", "dittosr"], range: null, takes_effect: "Takes effect at once", env: "LARP_UPSCALER" },
  { section: "picture", key: "upscaler_mode", value: "default", title: "Upscaler mode", about: "", values: ["default", "native", "ultra quality", "quality", "balanced", "performance", "ultra performance"], range: null, takes_effect: "Takes effect at once", env: null },
  { section: "picture", key: "upscaler_sharpening", value: "default", title: "Upscaler sharpening", about: "", values: ["default", "off", "0.1", "0.2", "0.3", "0.5", "1"], range: null, takes_effect: "Takes effect at once", env: null },
  { section: "picture", key: "frame_generation", value: "2x", title: "Frame generation", about: "", values: ["default", "off", "2x", "3x", "4x", "5x", "6x"], range: null, takes_effect: "Takes effect at once", env: null },
  { section: "picture", key: "frame_generator", value: "dlss", title: "Frame generator", about: "", values: ["default", "dlss", "fsr", "mvfg", "ditto"], range: null, takes_effect: "Takes effect at once", env: null },
  { section: "picture", key: "reflex", value: "default", title: "NVIDIA Reflex", about: "", values: ["default", "off", "on", "boost"], range: null, takes_effect: "Takes effect at once", env: null },
  { section: "picture", key: "texture_detail", value: "default", title: "Texture detail", about: "", values: ["default", "full", "1 level down", "2 levels down"], range: null, takes_effect: "Takes effect at once", env: null },
  { section: "picture", key: "resolution", value: "default", title: "Resolution", about: "", values: ["default", "2560x1440", "1920x1080"], range: null, takes_effect: "Takes effect at the next start", env: null },
  { section: "picture", key: "exposure", value: "default", title: "Exposure", about: "", values: ["default", "-0.5", "0.0", "+0.5"], range: null, takes_effect: "Takes effect at once", env: null },
  { section: "picture", key: "gamma", value: "default", title: "Gamma", about: "", values: ["default"], range: [0, 30], takes_effect: "Takes effect at once", env: null },
  { section: "picture", key: "motion_blur", value: "default", title: "Motion blur", about: "", values: ["default", "off", "on"], range: null, takes_effect: "Takes effect at once", env: null },
  { section: "picture", key: "first_person", value: "default", title: "First-person view", about: "", values: ["default", "off", "on"], range: null, takes_effect: "Takes effect at once", env: null },
  { section: "picture", key: "hud_scale", value: "default", title: "HUD scale", about: "", values: ["default", "75%", "100%", "125%"], range: null, takes_effect: "Takes effect at once", env: null },
  { section: "picture", key: "hud_placement", value: "default", title: "HUD placement", about: "", values: ["default", "centered", "screen edges"], range: null, takes_effect: "Takes effect at once", env: null },
  { section: "untested", key: "rt_directional_shadows", value: "default", title: "Ray-traced sun shadows", about: "", values: ["default", "low", "medium", "high", "ultra"], range: null, takes_effect: "Takes effect at once", env: null },
  { section: "untested", key: "rt_local_shadows", value: "default", title: "Ray-traced local shadows", about: "", values: ["default", "low", "medium", "high", "ultra"], range: null, takes_effect: "Takes effect at once", env: null },
  { section: "untested", key: "bvh_quality", value: "default", title: "BVH quality", about: "", values: ["default", "low", "medium", "high", "ultra"], range: null, takes_effect: "Takes effect at once", env: null },
];
const controls: [string, string][] = [
  ["move_up", "W"], ["move_down", "S"], ["move_left", "A"], ["move_right", "D"], ["sprint", "SPACE"], ["crouch", "SHIFT"], ["reload", "CTRL"],
  ["jump", "R"], ["enter_vehicle", "F"], ["interact", "E"], ["weapon_wheel", "TAB"], ["cover", "Q, MOUSE3"], ["look_behind", "C"], ["focus", "CAPSLOCK"],
  ["handbrake", "SPACE"], ["horn", "E"], ["radio_wheel", "Q"], ["headlights", "H"], ["menu", "ESC"], ["view", "V"], ["dpad_up", "UP, T"], ["lmb_melee", "1"],
];
const overview = {
  config: { larp_root: "C:\\Juegos\\larp-v1.3.0-windows-FULL\\Larp", console: "s", hdr: false, intro: false, backup_before_launch: true, keep_auto_backups: 10, shortcut_offered: false, input: "auto", prompts: "auto", coop: { role: "host", name: "Jugador", host: "", port: 27960, token: "3f9a1c07b2e4d865", upnp: true }, ports: [] as unknown[], active_port: "larpcity-1", mode: (new URLSearchParams(location.search).get("modo") ?? "facil"), onboarded: !new URLSearchParams(location.search).has("asistente"), laptop_mode: true },
  root_ok: true, root_error: "", build_line: "LarpCity v1.3.0 - Windows NVIDIA (FULL)", version: "v1.3.0", game_dir: "D:\\Juegos\\juego-xbox",
  running_pid: null, session: null, sandbox_ready: false, port_name: new URLSearchParams(location.search).has("vodka") ? "VODKA" : "LarpCity", sandbox_elsewhere: new URLSearchParams(location.search).has("vodka") ? ["LarpCity v1.3.0"] : [], coop_ready: false, lan_ip: "192.168.1.40", console_mode: new URLSearchParams(location.search).has("consola"), main_settings: true, last_session: new URLSearchParams(location.search).has("cierre") ? { profile: "main", console: "s", started: "11/12/2026 18:02", minutes: 0.4, exit_code: -1073741819, avg_fps: 0, low_fps: 0, peak_vram: null, warnings: 2, errors: 1, safe: false, verdict: null, crash: { title: "El juego se cerró al abrirse", cause: "El registro del juego no dice por qué. Tenías 2 mods puestos: lo primero es probar sin mods, sin quitar nada.", fixes: ["safe", "diagnose", "help"], evidence: ["ERROR larp_hle::modules::kernel: host DLL: refused dll=\"rpcrt4.dll\""], mods: ["Kerosene", "Spotify Radio"] } } : null,
};
const hardware = {
  cpu: "AMD Ryzen AI 9 HX 370 w/ Radeon 890M", cores: 24, ram_mb: 31864, ram_free_mb: 12294, commit_limit_mb: 64632, commit_used_mb: 31927,
  os: "Windows 11 (26340)", host: "", nvidia: true, rtx_gen: 50, gpus: [{ name: "NVIDIA GeForce RTX 5070 Laptop GPU", vram_mb: 8151, vram_used_mb: 0, driver: "621.24", temp_c: 39.7 }],
};
const report = {
  found: true, build: "", console: "Xbox Series S", gpu: "", shader_heap_mib: 1024, settings_line: "",
  capabilities: [
    { name: "dittosr", available: false, detail: "" }, { name: "fg-dlss", available: true, detail: "at most 5 generated to each frame of the title (6x)" },
    { name: "fg-fsr", available: true, detail: "at most 1 generated to each frame of the title (2x)" }, { name: "fg-mvfg", available: true, detail: "(6x)" },
    { name: "fg-dittosr", available: false, detail: "" },
  ],
  samples, pacing: samples.map(() => ({ frames: 300, median: 16.6, p95: 17.3, p99: 18, longest: 20 })),
  warnings: ["2026-12-09T18:30:39Z WARN larp_gpu::pipeline::make: pipelines: Windows commit headroom fell below 4 GiB"], errors: [],
  last_lines: ["title: ending (suspended)"], exit_line: "title: ending (suspended)", modified: "2026-12-09 19:44",
  summary: { samples: 55, avg_fps: 29.5, median_fps: 26.3, low_fps: 21.2, max_fps: 32, avg_gpu_ms: 0, avg_gpu_busy: 84, peak_vram: 6080, vram_budget: 7123 },
};

const port = (id: string, name: string, root: string, active: boolean, kind = "larpcity", version = "") => ({
  id, kind, name, root, added: "2026-12-09 19:00", active, ok: true, error: "", version, installed: kind === "larpcity" ? "v1.3.0" : version, game_dir: "D:\\Juegos\\juego-xbox", game_ok: true, managed: kind === "larpcity", scripted: false,
});
const KINDS = [
  { kind: "larpcity", name: "LarpCity", repo: "larpcity/larp", about: "El más usado (más de 15.000 estrellas en GitHub). Ocaso lo controla del todo: gráficos, controles, mods, partidas y co-op.", best_for: "El original y el más usado. Para gráficas AMD o Intel, y para jugar en co-op.", warn: "", how: "install", asset: "", managed: true },
  { kind: "revictory", name: "ReVIctory", repo: "ReTerryDavis/ReVIctory", about: "Un solo programa con su propio menú, que prepara los gráficos y aplica ajustes según tu gráfica. Ocaso lo instala aparte y lo abre con tu juego.", best_for: "Pensado sobre todo para gráficas AMD Radeon RX 7000 y 9000.", warn: "En NVIDIA está aún en pruebas. Pide 32 GB de RAM y un archivo de paginación grande. Sus partidas van aparte de las de LarpCity.", how: "install", asset: "victory.exe", managed: false },
  { kind: "darner", name: "Darner", repo: "tyr0nsur/Darner", about: "Un solo programa, muy activo (versiones nuevas casi a diario), con su propio menú dentro del juego (F1). Ocaso lo instala aparte y lo abre con tu juego.", best_for: "Para probar sus mejoras de rendimiento, con NVIDIA o AMD.", warn: "Necesita el Visual C++ 2015-2022 x64 de Microsoft. La primera vez te ofrece en su ventana descargar los archivos de DLSS o FSR: contesta Y. Sus partidas van aparte de las de LarpCity.", how: "install", asset: "darner.exe", managed: false },
];
const portsState = {
  ports: [
    { ...port("larpcity-1", "LarpCity 1.3", "C:\\Juegos\\larp-v1.3.0-windows-FULL\\Larp", true), has_cache: true },
    { ...port("larpcity-3", "LarpCity (D:)", "D:\\LARP\\larp-v1.3.0-windows-FULL\\Larp", false), has_cache: false },
    { ...port("larpcity-4", "LarpCity (disco externo)", "E:\\LARP\\Larp", false), ok: false, error: "no encuentro el disco E: conéctalo o enciéndelo y vuelve aquí", game_ok: false, missing_drive: "E" },
    { ...port("larpcity-2", "LarpCity", "C:\\Juegos\\larp-v1.3.1-windows-FULL\\Larp", false), ok: false, error: "falta configurarlo: decirle dónde está el juego", installed: "", game_dir: "", game_ok: false, needs_setup: true },
    port("darner-1", "Darner", "D:\\Darner", false, "darner", "v2026.12.09.02"),
  ],
  kinds: KINDS,
  active: "larpcity-1",
};
const gameOk = { dir: "D:\\Juegos\\juego-xbox", ok: true, problems: [] as string[], notes: [] as string[] };
const setupState = (id: string, done: boolean) => ({
  id, name: id === "larpcity-2" ? "LarpCity" : "LarpCity 1.3", root: "C:\\Juegos\\Larp",
  game: done ? gameOk : null,
  candidates: done ? [] : [gameOk, { dir: "E:\\Copia\\juego", ok: false, problems: ["no hay archivos .rpf (appdata0.rpf, common.rpf, levels.rpf...): la copia del juego está incompleta"], notes: [] }],
  heap: { nvidia: true, vram_mb: 8151, current_mb: done ? 1024 : null, recommended_mb: 1024, ok: done },
  ready: done,
});
const catalog = [
  { kind: "vodka", name: "VODKA", repo: "skuza-oss/vodka", about: "Una versión de LarpCity hecha para sacar más fps, con su propio programa para ajustarlo y jugar. Muy activo: a veces varias versiones al día. Ocaso lo instala aparte y lo abre.", best_for: "Recomendado: el que mejor va. Para gráficas NVIDIA GeForce RTX; no vale para AMD ni Intel.", warn: "Sus partidas y su caché de shaders van aparte de las de LarpCity: la primera partida tarda de 30 a 60 minutos en prepararla, y tu LarpCity no se toca. Para traer tus partidas de LarpCity, usa su página «PC Setup» (guarda antes las suyas).", how: "install", asset: "vodka-win64.zip", managed: false, latest: "v0.5.5", published: "2026-12-11", size: 17181336, page: "https://github.com/skuza-oss/vodka/releases/tag/v0.5.5", error: "" },
  { ...KINDS[0], latest: "v1.3.0", published: "2026-12-09", size: 132928911, page: "https://github.com/larpcity/larp/releases/tag/v1.3.0", error: "" },
  { ...KINDS[1], latest: "v0.10.0", published: "2026-12-09", size: 117436928, page: "https://github.com/ReTerryDavis/ReVIctory/releases/tag/v0.10.0", error: "" },
  { ...KINDS[2], latest: "v2026.12.10.05", published: "2026-12-10", size: 40531968, page: "https://github.com/tyr0nsur/Darner/releases/tag/v2026.12.10.05", error: "" },
];

const handlers: Record<string, (a: Record<string, unknown>) => unknown> = {
  overview: () => overview,
  set_config: (a) => { Object.assign(overview.config, a.patch as object); return overview.config; },
  set_settings: () => 7,
  ports_list: () => portsState,
  ports_activate: (a) => { portsState.ports.forEach((p) => (p.active = p.id === a.id)); portsState.active = String(a.id); return portsState; },
  ports_detect: () => [],
  ports_catalog: () => catalog,
  transfer_state: () => ({ places: [
    { id: "larp:larpcity-1:main", label: "LarpCity 1.3, historia", title_dir: "", exists: true, stories: 7, writable: true },
    { id: "larp:larpcity-1:sandbox", label: "LarpCity 1.3, sandbox", title_dir: "", exists: true, stories: 2, writable: true },
    { id: "darner", label: "Darner", title_dir: "", exists: true, stories: 3, writable: true },
  ], backups: [{ place: "larp-larpcity-1-main", file: "20261210-221500-antes-de-traer.zip", size: 812000 }], xbox_downloads: ["C:\\Users\\jugador\\AppData\\Local\\SaveGarage\\xbox-cloud\\downloads\\2026-12-10"] }),
  transfer_scan: () => ({ source: "x", warnings: [], saves: [
    { id: "a1", name: "SARC0015", label: "Autoguardado", story: true, kind: "descarga de la nube de Xbox", location: "wgs", title: "(Autoguardado) Capítulo 3", saved: 1781120000, ok: true, problems: [] },
    { id: "b2", name: "SARC0002", label: "Ranura 3", story: true, kind: "descarga de la nube de Xbox", location: "wgs", title: "Un buen negocio", saved: 1781000000, ok: true, problems: [] },
    { id: "c3", name: "Player", label: "Tu perfil", story: false, kind: "descarga de la nube de Xbox", location: "wgs", title: "Player", saved: 0, ok: true, problems: [] },
  ] }),
  transfer_place_saves: () => [{ id: "z", name: "SARC0015", label: "Autoguardado", story: true, kind: "", location: "", title: "(Autoguardado) Moses", saved: 1781100000, ok: true, problems: [] }],
  // in the preview the beta channel also shows a signed-in Xbox account, to see the upload
  xbox_status: () => ((overview.config as { channel?: string }).channel === "beta" ? { signed_in: true, gamertag: "PerfilPrueba" } : { signed_in: false, gamertag: "" }),
  xbox_cloud_slots: () => ({ gamertag: "PerfilPrueba", slots: [{ name: "SARC0001", display: "Partida 1" }, { name: "SARC0015", display: "Autoguardado" }] }),
  xbox_upload: () => "Subida a la nube de PerfilPrueba en la ranura Autoguardado. Abre el juego en la Xbox con esa cuenta para verla. La copia de cómo estaba tu nube está en C:\\Users\\jugador\\AppData\\Local\\Ocaso\\nube-xbox\\antes-de-subir-20261211.",
  xbox_login: () => ({ user_code: "ABCD-1234", verification_uri: "https://www.microsoft.com/link", expires_in: 900 }),
  inapp_site: () => null,
  power_status: () => ({ battery: true, on_battery: true, percent: 64, gpu_temp: 71, laptop_mode: true, saved: false }),
  discord_state: () => ({ config: { enabled: true, app_id: "", allow_join: false }, status: "conectado" }),
  discord_set: (a: any) => ({ config: a.config, status: "" }),
  transfer_import: () => "Traído a LarpCity 1.3, historia: Autoguardado, Ranura 3. Lo que había está guardado en 20261210-221500-antes-de-traer.zip.",
  ports_update: () => "Darner actualizado a v2026.12.10.05. La versión anterior queda como darner.exe.v2026.12.09.02.bak.",
  ports_open: () => "Darner abierto con series-s.cmd (Xbox Series S).",
  ports_game_dir: () => "Se abre el configurador de Darner: elige ahí la carpeta del juego.",
  ports_latest: () => ({ current: "", latest: "v1.3.0", newer: true, title: "LarpCity v1.3.0", notes: "", published: "2026-12-01", url: "", asset: { name: "larp-v1.3.0-windows-FULL.zip", browser_download_url: "", size: 1650000000 }, sums: null }),
  game_find: () => ["D:\\Juegos\\juego-xbox"],
  game_set_dir: (a) => a.dir,
  larp_setup: (a) => setupState(String(a.id ?? "larpcity-1"), a.id !== "larpcity-2"),
  larp_setup_game: (a) => ({ ...setupState(String(a.id), true), heap: { nvidia: true, vram_mb: 8151, current_mb: null, recommended_mb: 1024, ok: false } }),
  larp_setup_heap: (a) => setupState(String(a.id), true),
  cache_status: () => ({ name: "LarpCity v1.3.0 (D:)", has_cache: false, other: { id: "larpcity-1", name: "LarpCity v1.3.0 (Descargas)", files: 94668 } }),
  play: () => ({ pid: 4242, backup: null, mods: [], power: null }),
  coop_mod_state: () => ({ installed: true, bot: true, folder: "" }),
  init_coop_from: () => { overview.coop_ready = true; return "partidas copiadas desde sandbox"; },
  zip_logs: () => "C:\\Users\\jugador\\Desktop\\ocaso-informe.zip",
  get_settings: () => settings,
  get_options: () => ({ frame_rate: "60", stream_budget: "default" }),
  get_controls: () => controls,
  list_slots: (a) => (a.profile === "main" ? slots : []),
  list_backups: () => [],
  mods_state: () => ({ library: [], other_locations: [], mods_folder: "" }),
  ocaso_check: () => null,
  ocaso_set_channel: (a) => { (overview.config as { channel?: string }).channel = a.channel as string; return null; },
  ocaso_versions: () => ({ current: "2.1.10", channel: "estable", releases: [
    { version: "2.1.11", beta: true, date: "12/12/2026", notes: "" },
    { version: "2.1.10", beta: false, date: "11/12/2026", notes: "" },
    { version: "2.1.9", beta: false, date: "11/12/2026", notes: "" },
    { version: "2.1.8", beta: false, date: "11/12/2026", notes: "" },
  ] }),
  shop: () => {
    // the real catalogue, as the LarpCity player sees it (Kerosene installed, one update pending)
    const offers = catalogo.mods.filter((m) => m.builds.some((b) => b.ports.includes("larpcity"))).map((m) => {
      const b = m.builds.find((x) => x.ports.includes("larpcity"))!;
      const installed = m.id === "kerosene" ? "0.10.1-alpha" : m.id === "spotify-radio" ? b.version : "";
      const blocked = m.loader === "xinput1_4.dll" && m.id !== "kerosene" ? "usa el mismo cargador (xinput1_4.dll) que Kerosene: quita Kerosene para instalar este" : "";
      return { ...m, how: m.how ?? "", how_en: m.how_en ?? "", loader: m.loader ?? "", requires: m.requires ?? [], conflicts: m.conflicts ?? [], images: m.images ?? [], featured: !!m.featured, experimental: !!m.experimental, build: { ...b, date: b.date ?? "", changelog: b.changelog ?? "" }, installed, update: installed !== "" && installed !== b.version, versions: m.builds.map((x) => x.version), blocked };
    });
    const packs = (catalogo.packs ?? []).map((p) => ({ ...p, missing: [], installed: p.mods.filter((id) => offers.some((o) => o.id === id && o.installed)).length }));
    return { port_name: "LarpCity", port_kind: "larpcity", error: "", orphans: [], offers, packs };
  },  shop_plan: (a) => (a.ids as string[]).includes("lightbar") ? ["vise", "lightbar"] : a.ids,
  shop_history: () => [{ when: "2026-12-11 18:20", action: "actualizar", id: "kerosene", name: "Kerosene", version: "0.10.1-alpha", from: "0.10.0-alpha", ok: true, error: "" }],
  shop_image: () => Promise.reject("sin imagen en la vista previa"),  pipeline_count: () => 83488,
  set_coop: (a) => { (overview.config as unknown as Record<string, unknown>).coop = a.coop; return overview.config; },
  coop_new_code: () => overview.config,
  coop_status: () => null,
  console_setup_status: () => ({ installed: true, user: "Consola", installed_at: "2026-12-10 13:30:00", autologon_pending: false, available: true }),
  ghelper_status: () => ({ installed: true, running: true, performance: "turbo", gpu: "estándar" }),
  bench_status: () => ({ running: false, elapsed: 0, total: 90, label: "", last: null, error: null }),
  bench_list: () => [
    { file: "b.json", label: "modo consola", mode: "consola", created: "10/12/2026 14:10", seconds: 90, frames_source: "PresentMon", frames_note: "", frames: 5300, avg_fps: 58.9, low1_fps: 44.1, low01_fps: 31.2, ft_p50: 16.7, ft_p95: 19.8, ft_p99: 22.7, ft_max: 41.0, ram_used_avg_mb: 14100, ram_used_max_mb: 14600, game_ram_max_mb: 9100, vram_avg_mb: 6900, vram_max_mb: 7350, gpu_util_avg: 93, gpu_temp_avg: 74, gpu_temp_max: 78, gpu_power_avg: 92, cpu_temp_avg: 82, cpu_temp_max: 88, console: "consola", profile: "main" },
    { file: "a.json", label: "sesión normal", mode: "normal", created: "10/12/2026 13:40", seconds: 90, frames_source: "PresentMon", frames_note: "", frames: 5100, avg_fps: 56.2, low1_fps: 39.5, low01_fps: 27.0, ft_p50: 17.1, ft_p95: 21.0, ft_p99: 25.3, ft_max: 52.0, ram_used_avg_mb: 17800, ram_used_max_mb: 18400, game_ram_max_mb: 9050, vram_avg_mb: 7100, vram_max_mb: 7600, gpu_util_avg: 91, gpu_temp_avg: 75, gpu_temp_max: 79, gpu_power_avg: 90, cpu_temp_avg: 84, cpu_temp_max: 90, console: "normal", profile: "main" },
  ],
  coop_echo: (a) => a.on,
  coop_echo_running: () => false,
  coop_ping: () => ({ ok: true, received: 5, sent: 5, avg_ms: 3.4, max_ms: 6.1, host_name: "EchoHost", detail: "Hay conexión: podéis jugar en esta red." }),
  init_coop: () => { overview.coop_ready = true; return ""; },
  hardware: () => hardware,
  heavy_processes: () => [{ pid: 4120, name: "chrome.exe", mb: 1480, closable: true }, { pid: 980, name: "MsMpEng.exe", mb: 410, closable: false }],
  perf_report: () => report,
  sessions: () => [],
  diagnose: () => [
    { id: "larp", title: "LarpCity", status: "ok", detail: "LarpCity v1.3.0 - Windows NVIDIA (FULL). larp.exe coincide con el SHA-256 de BUILD.txt.", action: null },
    { id: "cache", title: "Caché de shaders y pipelines", status: "ok", detail: "cache\\pipelines, shaders y dstorage están en su sitio. Ocaso nunca borra ni mueve la caché.", action: "count_pipelines" },
    { id: "heap", title: "Memoria de shaders de NVIDIA", status: "warn", detail: "1024 MiB. LarpCity recomienda 2048 MiB para evitar el cierre 0x887A0005 (Device Lost).", action: "nv_profile" },
  ],
};

export function previewInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const h = handlers[cmd];
  return new Promise((res, rej) => window.setTimeout(() => (h ? res(h(args ?? {}) as T) : rej(`vista previa: ${cmd} no disponible`)), 120));
}
