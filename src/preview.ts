import catalogo from "../tienda/catalogo-3.json";
import { vodkaToolsPreview } from "./preview-vodka-tools";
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
  config: { larp_root: "C:\\Juegos\\larp-v1.3.0-windows-FULL\\Larp", console: "s", hdr: false, intro: false, backup_before_launch: true, keep_auto_backups: 10, shortcut_offered: false, input: "auto", prompts: "auto", online_name: "", ports: [] as unknown[], active_port: "larpcity-1", mode: (new URLSearchParams(location.search).get("modo") ?? "facil"), onboarded: !new URLSearchParams(location.search).has("asistente"), laptop_mode: true },
  root_ok: true, root_error: "", build_line: "LarpCity v1.3.0 - Windows NVIDIA (FULL)", version: "v1.3.0", game_dir: "D:\\Juegos\\juego-xbox",
  running_pid: null, session: null, sandbox_ready: false, port_name: new URLSearchParams(location.search).has("vodka") ? "VODKA" : "LarpCity", sandbox_elsewhere: new URLSearchParams(location.search).has("vodka") ? ["LarpCity v1.3.0"] : [], console_mode: new URLSearchParams(location.search).has("consola"), main_settings: true, last_session: new URLSearchParams(location.search).has("cierre") ? { profile: "main", console: "s", started: "11/12/2026 18:02", minutes: 0.4, exit_code: -1073741819, avg_fps: 0, low_fps: 0, peak_vram: null, warnings: 2, errors: 1, safe: false, verdict: null, crash: { title: "El juego se cerró al abrirse", cause: "El registro del juego no dice por qué. Tenías 2 mods puestos: lo primero es probar sin mods, sin quitar nada.", fixes: ["safe", "diagnose", "help"], evidence: ["ERROR larp_hle::modules::kernel: host DLL: refused dll=\"rpcrt4.dll\""], mods: ["Kerosene", "Spotify Radio"] } } : null,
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
  { kind: "larpcity", name: "LarpCity", repo: "git.larpcity.xyz/larpcity/larp", about: "El original y el más usado, ahora en su propia página (git.larpcity.xyz) desde que GitHub lo retiró. Ocaso lo controla del todo: gráficos, controles, mods, partidas y online.", best_for: "Para gráficas AMD o Intel: Ocaso baja la versión hecha para tu gráfica.", warn: "", how: "install", asset: "", managed: true, frozen: false },
  { kind: "revictory", name: "ReVIctory", repo: "git.gtahub.st/github/ReTerryDavis--ReVIctory", about: "Un solo programa con su propio menú, que prepara los gráficos y aplica ajustes según tu gráfica. Ocaso lo instala aparte y lo abre con tu juego.", best_for: "Pensado sobre todo para gráficas AMD Radeon RX 7000 y 9000.", warn: "Sin actualizaciones: GitHub lo retiró por una reclamación legal y su autor no lo ha vuelto a publicar. Ocaso instala su última versión (v0.10.0) desde una copia, comprobada con la huella que publicaba GitHub. En NVIDIA está aún en pruebas. Pide 32 GB de RAM y un archivo de paginación grande. Sus partidas van aparte de las de LarpCity.", how: "install", asset: "victory.exe", managed: false, frozen: true },
  { kind: "darner", name: "Darner", repo: "git.gtahub.st/TrustNo1/Darner", about: "Un solo programa, muy activo (versiones nuevas casi a diario), con su propio menú dentro del juego (F1). Ocaso lo instala aparte y lo abre con tu juego.", best_for: "Para probar sus mejoras de rendimiento, con NVIDIA o AMD.", warn: "Necesita el Visual C++ 2015-2022 x64 de Microsoft. Desde la v2026.12.17.01 ya no trae DLSS 5 (nvngx_dlssnr.dll). La primera vez te ofrece en su ventana descargar los archivos de DLSS o FSR: contesta Y. Sus partidas van aparte de las de LarpCity.", how: "install", asset: "darner.exe", managed: false, frozen: false },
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
  { kind: "vodka", name: "VODKA", repo: "github.com/skuza-oss/vodka", about: "Una versión de LarpCity hecha para sacar más fps. Ocaso lo instala aparte, le pone lo que necesita y lo juegas desde «jugar», como LarpCity: gráficos, partidas y copias incluidos. Muy activo: a veces varias versiones al día.", best_for: "Recomendado: el que mejor va. Para gráficas NVIDIA GeForce RTX; en AMD Radeon RX 6000 o más nuevas es experimental, y en Intel está sin probar.", warn: "Sus partidas y su caché de shaders van aparte de las de LarpCity: la primera partida tarda de 30 a 60 minutos en prepararla, y tu LarpCity no se toca. Tus partidas de LarpCity se pasan desde «traer partida». Los controles de Ocaso son solo para LarpCity.", how: "install", asset: "vodka-win64.zip", managed: true, frozen: false, latest: "v0.8.1", published: "2026-12-19", size: 24866132, page: "https://github.com/skuza-oss/vodka/releases/tag/v0.8.1", error: "", source: "GitHub", note: "" },
  { ...KINDS[0], latest: "v1.3.1", published: "2026-12-11", size: 133940605, page: "https://git.larpcity.xyz/larpcity/larp/releases/tag/v1.3.1", error: "", source: "git.larpcity.xyz", note: "" },
  { ...KINDS[1], latest: "v0.10.0", published: "2026-12-09", size: 117436928, page: "https://git.gtahub.st/github/ReTerryDavis--ReVIctory/releases/tag/v0.10.0", error: "", source: "git.gtahub.st", note: "" },
  { ...KINDS[2], latest: "v2026.12.18.02", published: "2026-12-19", size: 50323968, page: "https://git.gtahub.st/TrustNo1/Darner/releases/tag/v2026.12.18.02", error: "", source: "git.gtahub.st", note: "" },
];

const onlineState = {
  mods: [
    { id: "vimp", name: "VI:MP", author: "VI-MP", page: "https://github.com/VI-MP/VI-MP", license: "GPL-3.0", players: 32, installed: new URLSearchParams(location.search).has("online"), version: "v0.3.4", latest: "v0.3.4", latest_error: "", pointed_at: "" },
    { id: "americasm", name: "AmericasM", author: "Vonsek", page: "https://github.com/Vonsek/AmericasM", license: "AGPL-3.0", players: 64, installed: false, version: "", latest: "v3.3.0", latest_error: "", pointed_at: "" },
  ],
  name: "",
  trainer_beside: "",
  online_mods: ["Kerosene"],
};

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
  xbox_cloud_slots: () => ({ gamertag: "PerfilPrueba", beta: (overview.config as { channel?: string }).channel === "beta", lock_pending: false, slots: [
    { name: "SARC0001", label: "Ranura 2", display: "SARC0001", client_file_time: "2026-12-10T21:00:00.000Z", size: 812000, title: "La huida", saved: 1781000000 },
    { name: "SARC0015", label: "Autoguardado", display: "SARC0015", client_file_time: "2026-12-11T20:00:00.000Z", size: 830000, title: "(Autoguardado) Capítulo 2", saved: 1781050000 },
  ], undo: { date: "2026-12-11T20:10:00.000000Z", slot: "SARC0015", label: "Autoguardado", title: "(Autoguardado) Moses", back_title: "(Autoguardado) Capítulo 2", back_saved: 1781050000 } }),
  // a laptop in «max efficiency» with its GPU capped, as measured on a real RTX 5070 Laptop
  power_limits: () => ({ battery: true, on_battery: false, battery_saver: false, overlay: "max_eficiencia", effective_mode: 1, cpu_max_pct: 100, cpu_boost: 5,
    gpu: { name: "NVIDIA GeForce RTX 5070 Laptop GPU", enforced_w: 65, max_w: 100, default_w: 55, draw_w: 12, reasons: ["sw_power_cap"] }, hybrid: true,
    findings: [{ level: "warn", code: "power_mode", text: "Tu portátil está en ahorro: la gráfica tiene 65 W de 100 (el modo de energía de Windows está en «máxima eficiencia»)." }], limited: true }),
  open_power_settings: () => undefined,
  autotune_status: () => ({ mode: "proponer", muted: [], last: "", history: [], pending: { id: "p1", created: "2026-12-18 22:40", root: "C:\\vodka\\VODKA", profile: "main", diagnosis: "vram", reason: "La memoria de vídeo se llenó en las dos últimas partidas (97 %), y eso da tirones.", avg_fps: 52, low_fps: 38, hitches: 14, vram_pct: 97, changes: [{ key: "texture_detail", from: "full", to: "1 level down" }], action: "" } }),
  playtime_days: () => [{ day: "2026-12-18", port: "VODKA", version: "0.8.1", minutes: 95, sessions: 2 }],
  photos_list: () => {
    const place = { port_id: "vodka-1", port_name: "VODKA 0.8.1", profile: "main", dir: "C:\\vodka\\VODKA\\data\\screenshots", exists: true, count: 3, bytes: 9_600_000 };
    const photo = (i: number, day: number) => ({ path: `${place.dir}\\photo-${i}.png`, name: `photo-${i}.png`, size: 3_200_000, taken: `2026-12-${day} 21:${10 + i}`, taken_ts: 1781100000 + i * 3600, width: 1920, height: 1200, port_id: place.port_id, port_name: place.port_name, profile: "main" });
    return { places: [place], photos: [photo(3, 18), photo(2, 17), photo(1, 16)] };
  },
  // a sunset over the sea as the preview's photo, drawn here (no game art)
  photos_thumb: () => "data:image/svg+xml;utf8," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 200"><defs><linearGradient id="s" x2="0" y2="1"><stop offset="0" stop-color="#3b1d5e"/><stop offset=".6" stop-color="#f0606f"/><stop offset="1" stop-color="#ffb36b"/></linearGradient></defs><rect width="320" height="200" fill="url(#s)"/><circle cx="160" cy="135" r="42" fill="#ffd27a"/><rect y="140" width="320" height="60" fill="#2a1840"/></svg>'),
  saves_cloud_state: () => ({ folder: "C:\\Users\\jugador\\OneDrive", keep: 10, last_copy: "20261218-210000-antes-de-jugar.zip", last_copy_at: "2026-12-18 21:00", last_error: "", folder_ok: true, target: "C:\\Users\\jugador\\OneDrive\\Ocaso\\partidas-historia", suggestions: [{ name: "OneDrive", path: "C:\\Users\\jugador\\OneDrive" }], copies: [{ place: "nube", file: "20261218-210000-antes-de-jugar.zip", size: 812000 }] }),
  shop_hotkeys: () => ({ port_kind: "vodka", port_name: "VODKA 0.8.1", port_keys: [["F9", "rendimiento"], ["F10", "ajustes"], ["F11", "descartar avisos"]], mods: [{ id: "larp-achievements", name: "SumoNoir Achievements", keys: ["F11"] }, { id: "vise", name: "VISE", keys: ["F4"] }], clashes: [{ key: "F11", name: "SumoNoir Achievements", with: "VODKA", what: "descartar avisos", port: true }], achievements: { id: "larp-achievements", name: "SumoNoir Achievements", current: "F11", suggested: "F12", files: ["C:\\vodka\\VODKA\\data\\achievements\\config.ini"] } }),
  xbox_upload_check: () => ({ slot: "SARC0015", label: "Autoguardado", title: "(Autoguardado) Moses", saved: 1781100000, problems: [] }),
  xbox_upload: () => "«(Autoguardado) Moses» ya está en la nube de PerfilPrueba, en el autoguardado. Espera un minuto antes de abrir el juego en la Xbox; si sale un conflicto de partidas, elige la de la nube. La copia de cómo estaba la ranura está en C:\\Users\\jugador\\AppData\\Local\\Ocaso\\nube-xbox\\antes-de-subir-20261211\\SARC0015.",
  xbox_undo: () => "Deshecho: el autoguardado vuelve a tener «(Autoguardado) Capítulo 2» en la nube de PerfilPrueba. Espera un minuto antes de abrir el juego en la Xbox; si sale un conflicto de partidas, elige la de la nube.",
  xbox_cancel: () => null,
  xbox_release_lock: () => "Bloqueo soltado: la Xbox ya puede usar la nube.",
  xbox_logout: () => null,
  xbox_login: () => ({ user_code: "ABCD-1234", verification_uri: "https://www.microsoft.com/link", expires_in: 900 }),
  inapp_site: () => null,
  power_status: () => ({ battery: true, on_battery: true, percent: 64, gpu_temp: 71, laptop_mode: true, saved: false }),
  discord_state: () => ({ config: { enabled: true, app_id: "", allow_join: false }, status: "conectado" }),
  discord_set: (a: any) => ({ config: a.config, status: "" }),
  transfer_import: () => "Traído a LarpCity 1.3, historia: Autoguardado, Ranura 3. Lo que había está guardado en 20261210-221500-antes-de-traer.zip.",
  ports_update: () => "Darner actualizado a v2026.12.10.05. La versión anterior queda como darner.exe.v2026.12.09.02.bak.",
  ports_open: () => "Darner abierto con series-s.cmd (Xbox Series S).",
  ports_game_dir: () => "Se abre el configurador de Darner: elige ahí la carpeta del juego.",
  ports_latest: () => ({ current: "", latest: "v1.3.1", newer: true, title: "LarpCity v1.3.1 - NVIDIA, AMD, Intel Arc and Linux", notes: "", published: "2026-12-11", url: "https://git.larpcity.xyz/larpcity/larp/releases/tag/v1.3.1", asset: { name: "larp-v1.3.1-windows-FULL.zip", browser_download_url: "https://git.larpcity.xyz/larpcity/larp/releases/download/v1.3.1/larp-v1.3.1-windows-FULL.zip", size: 133940605 }, sums: { name: "SHA256SUMS.txt" }, forge: "git.larpcity.xyz", note: "" }),
  game_find: () => ["D:\\Juegos\\juego-xbox"],
  game_set_dir: (a) => a.dir,
  larp_setup: (a) => setupState(String(a.id ?? "larpcity-1"), a.id !== "larpcity-2"),
  larp_setup_game: (a) => ({ ...setupState(String(a.id), true), heap: { nvidia: true, vram_mb: 8151, current_mb: null, recommended_mb: 1024, ok: false } }),
  larp_setup_heap: (a) => setupState(String(a.id), true),
  cache_status: () => ({ name: "LarpCity v1.3.0 (D:)", has_cache: false, other: { id: "larpcity-1", name: "LarpCity v1.3.0 (Descargas)", files: 94668 } }),
  play: () => ({ pid: 4242, backup: null, mods: [], power: null }),
  online_state: () => onlineState,
  online_install: async (a) => {
    const m = onlineState.mods.find((x) => x.id === a.id)!;
    await new Promise((r) => setTimeout(r, 1200));
    m.installed = true; m.version = m.latest;
    return `${m.name} ${m.latest} instalado`;
  },
  online_open: (a) => { const m = onlineState.mods.find((x) => x.id === a.id)!; m.pointed_at = overview.config.larp_root; return `${m.name} abierto: elige un servidor y pulsa conectar`; },
  online_set_name: (a) => { onlineState.name = String(a.name).replace(/[^\p{L}\p{N} _.-]/gu, "").slice(0, 24).trim(); (overview.config as unknown as Record<string, unknown>).online_name = onlineState.name; return onlineState.name; },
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
  console_setup_status: () => ({ installed: true, user: "Consola", installed_at: "2026-12-10 13:30:00", autologon_pending: false, available: true }),
  ghelper_status: () => ({ installed: true, running: true, performance: "turbo", gpu: "estándar" }),
  bench_status: () => ({ running: false, elapsed: 0, total: 90, label: "", last: null, error: null }),
  bench_list: () => [
    { file: "b.json", label: "modo consola", mode: "consola", created: "10/12/2026 14:10", seconds: 90, frames_source: "PresentMon", frames_note: "", frames: 5300, avg_fps: 58.9, low1_fps: 44.1, low01_fps: 31.2, ft_p50: 16.7, ft_p95: 19.8, ft_p99: 22.7, ft_max: 41.0, ram_used_avg_mb: 14100, ram_used_max_mb: 14600, game_ram_max_mb: 9100, vram_avg_mb: 6900, vram_max_mb: 7350, gpu_util_avg: 93, gpu_temp_avg: 74, gpu_temp_max: 78, gpu_power_avg: 92, cpu_temp_avg: 82, cpu_temp_max: 88, console: "consola", profile: "main" },
    { file: "a.json", label: "sesión normal", mode: "normal", created: "10/12/2026 13:40", seconds: 90, frames_source: "PresentMon", frames_note: "", frames: 5100, avg_fps: 56.2, low1_fps: 39.5, low01_fps: 27.0, ft_p50: 17.1, ft_p95: 21.0, ft_p99: 25.3, ft_max: 52.0, ram_used_avg_mb: 17800, ram_used_max_mb: 18400, game_ram_max_mb: 9050, vram_avg_mb: 7100, vram_max_mb: 7600, gpu_util_avg: 91, gpu_temp_avg: 75, gpu_temp_max: 79, gpu_power_avg: 90, cpu_temp_avg: 84, cpu_temp_max: 90, console: "normal", profile: "main" },
  ],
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

// VODKA graphics and components (api-vodka-graphics.ts): open the preview with ?vodka.
const sw = ["off", "on"];
const pct = (xs: number[]) => xs.map((x) => `${x}%`);
const vd = (key: string, category: string, values: string[], def: string, extra: Record<string, unknown> = {}) =>
  ({ key, category, store: "ini", values, default: def, env: null, when: "now", experimental: false, src: "", ...extra });
const vodkaDefs = [
  vd("resolution", "pantalla", ["2560x1440", "1920x1080", "1280x720"], "", { store: "launch", when: "start" }),
  vd("display_mode", "pantalla", ["borderless", "windowed"], "borderless"), vd("hdr", "pantalla", sw, "off", { when: "start" }),
  vd("frame_rate", "pantalla", ["20", "30", "40", "60"], ""), vd("gamma", "pantalla", Array.from({ length: 31 }, (_, i) => String(i)), ""),
  vd("taa", "calidad", ["0", "1", "2"], ""), vd("motion_blur", "calidad", sw, ""), vd("depth_of_field", "calidad", sw, "on", { experimental: true, when: "start" }),
  vd("upscaler", "upscaling", ["off", "dlss", "fsr", "xess"], "auto"), vd("upscaler_mode", "upscaling", ["native", "ultra quality", "quality", "balanced", "performance", "ultra performance"], "performance"),
  vd("dlssPreset", "upscaling", ["M", "L", "K", "J", "E", "D", "C", "B", "A"], "", { store: "launch", when: "start" }),
  vd("frame_generation", "frame_gen", ["off", "2x", "3x", "4x"], "off"), vd("frame_generator", "frame_gen", ["dlss", "fsr", "xess"], "auto"),
  vd("reflex", "latencia", ["off", "on", "boost"], "on"), vd("frame_warp", "latencia", sw, "off", { experimental: true }),
  vd("frame_warp_reach", "latencia", ["1.0", "1.5", "1.9", "2.5", "3.0", "4.0"], "1.9", { experimental: true }),
  vd("ray_reconstruction", "ray_tracing", sw, "off"),
  vd("draw_scale", "cpu_streaming", pct([20, 30, 40, 50, 60, 70, 80, 90, 100, 125, 150]), "100%"), vd("subrenderWorkers", "cpu_streaming", ["auto", "5", "6", "7", "8"], "auto", { store: "launch", when: "start" }),
  vd("texture_detail", "memoria", ["full", "1 level down", "2 levels down"], "full"), vd("cardBudget", "memoria", ["4096", "6144", "8192"], "", { store: "launch", when: "start" }),
  vd("neural_rendering", "experimental", sw, "off", { experimental: true }), vd("neural_rendering_scale", "experimental", pct([100, 75, 50, 25]), "100%", { experimental: true }),
  vd("rain_fix", "experimental", sw, "launcher", { experimental: true }), vd("rainFix", "experimental", sw, "off", { store: "launch", when: "start", experimental: true }),
];
const vodkaCard = { vendor: "nvidia", name: "NVIDIA GeForce RTX 5070 Laptop GPU", rtx_gen: 50, driver: 62124, driver_text: "621.24", vram_mb: 8151 };
const vodkaGraphics = {
  defs: vodkaDefs, ini: { upscaler: "dlss", frame_generation: "2x", frame_generator: "fsr", frame_warp: "on" }, ini_error: "",
  launch: { rainFix: "default", resolution: "default" }, console: "s",
  machine: { cpu: hardware.cpu, threads: 24, ram_mb: 31864, card: vodkaCard, laptop: true, width: 1920, height: 1080 },
  issues: [
    { level: "error", code: "fw_fg", keys: ["frame_warp", "frame_generator"], text: "Reflex 2 Frame Warp funciona solo o con la generación de frames DLSS (2×, 3× o 4×); con la de FSR o XeSS se queda en pausa." },
    { level: "info", code: "fg_rendered", keys: ["frame_generation"], text: "Con generación de frames, parte de los fps que ves son generados: el juego responde al ritmo de los renderizados." },
  ],
  needs: [{ id: "dlss-latewarp", title: "NVIDIA Reflex 2 Frame Warp", why: "Reflex 2 Frame Warp está activado", ready: false }],
  profiles: ["rendimiento", "equilibrado", "calidad", "latencia", "experimental"].map((id) => ({
    plan: { id, settings: [], launch: [], console: "s", notes: id === "latencia" ? ["latency_no_fg", "vram_8", "laptop"] : ["fg_generated", "vram_8", "laptop"] },
    changes: [{ key: "upscaler_mode", store: "ini", from: "default", to: id === "rendimiento" ? "performance" : "quality" }, { key: "frame_generator", store: "ini", from: "fsr", to: "dlss" }],
    error: "",
  })),
  warp: null,
};
const runtimeItem = (id: string, title: string, version: string, folder: string, state: string, extra: Record<string, unknown> = {}) => ({
  id, title, version, folder, state, missing: state === "missing" ? ["x.dll"] : [], damaged: [], default: false, trust: "pin", signature: "",
  compat: { state: "ok", reason: "sirve para cualquier gráfica" }, origin: "github.com/NVIDIA/DLSS", can_restore: false, source_ref: "", ...extra,
});
const vodkaRuntimes = {
  card: vodkaCard,
  needs: vodkaGraphics.needs,
  items: [
    runtimeItem("agility", "Direct3D 12 Agility SDK", "1.620.2", "D3D12", "ok", { default: true, origin: "api.nuget.org" }),
    runtimeItem("dlss", "NVIDIA DLSS", "310.9.16", "dlss", "ok", { default: true, compat: { state: "ok", reason: "compatible con tu RTX 50" } }),
    runtimeItem("dlss-latewarp", "NVIDIA Reflex 2 Frame Warp", "310.7", "dlss", "missing", { trust: "nvidia", origin: "github.com/skuza-oss/vodka-runtimes", compat: { state: "ok", reason: "compatible con tu RTX 50" } }),
    runtimeItem("dlss-nr", "DLSS 5 Neural Rendering (RTX 50)", "310.9.16", "dlss", "missing", { trust: "nvidia", origin: "github.com/ShyVortex/dlss-unlocked", compat: { state: "ok", reason: "compatible con tu RTX 50" } }),
    runtimeItem("dlss-nr-compat", "DLSS 5 Neural Rendering (RTX 20/30/40, openNR)", "310.9.16.0", "dlss-nr-compat", "missing", { trust: "unsigned_pinned", origin: "github.com/ShyVortex/dlss-unlocked", compat: { state: "no", reason: "es para RTX 20 a 40; la tuya es una RTX 50" } }),
    runtimeItem("xess", "Intel XeSS", "3.0.2", "xess", "damaged", { damaged: ["libxess.dll"], origin: "github.com/intel/xess", can_restore: true }),
  ],
};
Object.assign(handlers, {
  vodka_graphics: () => (new URLSearchParams(location.search).has("vodka") ? vodkaGraphics : Promise.reject("esta página es para VODKA: elige un VODKA en «ports»")),
  vodka_check: () => vodkaGraphics.issues,
  vodka_set_launch: () => 1,
  vodka_apply_profile: () => 2,
  vodka_runtimes: () => vodkaRuntimes,
  vodka_runtime_action: () => "NVIDIA Reflex 2 Frame Warp 310.7 instalado y comprobado",
});

// VODKA versions and the check before playing (api-vodka-update.ts): ?vodka makes the active port a VODKA.
if (new URLSearchParams(location.search).has("vodka")) {
  overview.config.ports = [{ id: "vodka-1", kind: "vodka", name: "VODKA", root: "D:\\VODKA\\VODKA", added: "2026-12-11 12:29", version: "v0.7.2", game_dir: "D:\\Juegos\\juego-xbox" }];
  overview.config.active_port = "vodka-1";
}
const vodkaNote = (tag: string, line: string) => `## ${tag}\n\n${line}\n\n- Fixes and performance work.\n- Keep your existing cache.`;
const vodkaRel = (tag: string, published: string, size: number, kind: "keeps" | "once" | "unknown", quote: string) => ({
  tag, title: `VODKA ${tag}`, published, url: `https://github.com/skuza-oss/vodka/releases/tag/${tag}`, size, notes: vodkaNote(tag, quote || "Bug fixes."), cache: { kind, tag, quote }, from: "GitHub",
});
const vodkaVersions = {
  installed: "v0.7.2", from_exe: true, known: "v0.7.5",
  latest: vodkaRel("v0.7.5", "2026-12-15", 17181336, "keeps", "Keep your existing shader cache. v0.7.5 preserves 100% of existing CPU VSH5 shader translations and cached PSO blobs with zero full shader rebuild."),
  newer: true,
  between: [
    vodkaRel("v0.7.5", "2026-12-15", 17181336, "keeps", "Keep your existing shader cache. v0.7.5 preserves 100% of existing CPU VSH5 shader translations and cached PSO blobs with zero full shader rebuild."),
    vodkaRel("v0.7.4", "2026-12-15", 17150210, "keeps", "Zero-rebuild performance update."),
    vodkaRel("v0.7.3", "2026-12-14", 17102944, "keeps", "Zero-rebuild fixes."),
  ],
  cache: { kind: "keeps", tag: "v0.7.5", quote: "Keep your existing shader cache. v0.7.5 preserves 100% of existing CPU VSH5 shader translations and cached PSO blobs with zero full shader rebuild." },
  size: 17181336,
  older: [
    vodkaRel("v0.7.1", "2026-12-14", 16980112, "once", "Shader translations rebuild once."),
    vodkaRel("v0.7.0", "2026-12-12", 16900331, "once", "CPU shader translations will rebuild once."),
    vodkaRel("v0.6.3", "2026-12-12", 16201450, "unknown", ""),
  ],
  undo: { from: "v0.7.1", to: "v0.7.2", when: "2026-12-14 16:02:11", folder: "version-anterior-v0.7.1", placed: ["vodka.exe", "vodka-launcher.exe"], had: ["vodka.exe", "vodka-launcher.exe"], retired: [] },
  error: "",
  note: "",
};
const vodkaPreflight = {
  vodka: true, installed: "v0.7.2", known: "v0.7.5", ok: true,
  findings: [
    { level: "warn", code: "fw_fg", text: "Reflex 2 Frame Warp funciona solo o con la generación de frames DLSS (2×, 3× o 4×); con la de FSR o XeSS se queda en pausa." },
    { level: "warn", code: "runtime_needed", text: "NVIDIA Reflex 2 Frame Warp: Reflex 2 Frame Warp está activado y no está instalado; sin él, eso no funcionará. Instálalo en «componentes»." },
    { level: "info", code: "version_old", text: "Tienes VODKA v0.7.2; Ocaso está preparado para la 0.7.5. Algunos ajustes no existen en tu versión: actualízalo en «actualizar»." },
  ],
};
Object.assign(handlers, {
  vodka_versions: () => vodkaVersions,
  vodka_install_version: (a) => (a.tag === "v0.7.5"
    ? "VODKA actualizado a la v0.7.5. Tus partidas, ajustes y caché siguen igual; lo que cambió queda en version-anterior-v0.7.2."
    : `VODKA ha vuelto a la ${a.tag}. Tus partidas, ajustes y caché siguen igual; lo que cambió queda en version-anterior-v0.7.2.`),
  vodka_undo: () => "Deshecho: VODKA vuelve a la v0.7.1. Tus partidas, ajustes y caché siguen igual.",
  vodka_preflight: () => (new URLSearchParams(location.search).has("vodka") ? vodkaPreflight : { vodka: false, installed: "", known: "v0.7.5", ok: true, findings: [] }),
} as Record<string, (a: Record<string, unknown>) => unknown>);

Object.assign(handlers, vodkaToolsPreview);
export function previewInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const h = handlers[cmd];
  return new Promise((res, rej) => window.setTimeout(() => (h ? res(h(args ?? {}) as T) : rej(`vista previa: ${cmd} no disponible`)), 120));
}
