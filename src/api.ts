import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { previewInvoke } from "./preview";
import { askNoCache, CacheStatus } from "./cacheAsk";
import { LOCALE, t } from "./i18n";

// In a plain browser during development there is no backend: the preview answers instead.
const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
const invoke: typeof tauriInvoke = import.meta.env.DEV && !inTauri ? (previewInvoke as typeof tauriInvoke) : tauriInvoke;

export type ProfileKey = "main" | "sandbox" | "coop";
export const PROFILE_LABEL: Record<string, string> = { main: t("historia"), sandbox: "sandbox", coop: "online" };

export interface CacheManifest { larp_build: string; larp_version: string; gpu: string; driver: string; pipelines_listed: number; parts: string[]; files: number; bytes: number; created: string }
export interface CacheImportPreview {
  manifest: CacheManifest; same_build: boolean; same_gpu: boolean; same_driver: boolean; my_gpu: string; my_driver: string; my_build: string;
  has_pipelines: boolean; shader_files_here: number; refused: string | null;
}
export interface BenchResult {
  file: string; label: string; mode: string; created: string; port?: string; seconds: number; frames_source: string; frames_note: string; frames: number;
  avg_fps: number | null; low1_fps: number | null; low01_fps: number | null; ft_p50: number | null; ft_p95: number | null; ft_p99: number | null; ft_max: number | null;
  ram_used_avg_mb: number | null; ram_used_max_mb: number | null; game_ram_max_mb: number | null; vram_avg_mb: number | null; vram_max_mb: number | null;
  gpu_util_avg: number | null; gpu_temp_avg: number | null; gpu_temp_max: number | null; gpu_power_avg: number | null; cpu_temp_avg: number | null; cpu_temp_max: number | null;
  console: string; profile: string;
}
export interface ConsoleSetupState { installed: boolean; user: string; installed_at: string; autologon_pending: boolean; available: boolean }
export interface GHelperState { installed: boolean; running: boolean; performance: string; gpu: string }
export interface BenchStatus { running: boolean; elapsed: number; total: number; label: string; last: BenchResult | null; error: string | null }
export interface CacheProgress { phase: string; done: number; total: number }
/** One of the online mods (online.rs): VI:MP or AmericasM. */
export interface OnlineMod {
  id: "vimp" | "americasm"; name: string; author: string; page: string; license: string; players: number;
  installed: boolean; version: string; latest: string; latest_error: string; pointed_at: string;
}
export interface OnlineState { mods: OnlineMod[]; name: string; trainer_beside: string; online_mods: string[] }
export interface OnlineProgress { id: string; done: number; total: number }

export interface LauncherConfig {
  larp_root: string;
  console: "x" | "s";
  hdr: boolean;
  intro: boolean;
  backup_before_launch: boolean;
  keep_auto_backups: number;
  input: "auto" | "mnk" | "pad";
  prompts: "auto" | "xbox" | "playstation" | "keys";
  shortcut_offered: boolean;
  online_name?: string;
  ports: Port[];
  active_port: string;
  mode: "facil" | "experto";
  channel?: "estable" | "beta";
  onboarded: boolean;
  laptop_mode: boolean;
}

export interface PowerStatus { battery: boolean; on_battery: boolean; percent: number | null; gpu_temp: number | null; laptop_mode: boolean; saved: boolean }
export interface DiscordConfig { enabled: boolean; app_id: string; allow_join: boolean }
export interface DiscordState { config: DiscordConfig; status: string }

export interface Port { id: string; kind: string; name: string; root: string; added: string; version: string; game_dir: string }
export interface PortView extends Port { active: boolean; ok: boolean; error: string; installed: string; game_ok: boolean; managed: boolean; scripted: boolean; needs_setup?: boolean; has_cache?: boolean; missing_drive?: string }
export interface PortKind { kind: string; name: string; repo: string; about: string; best_for: string; warn: string; how: "install" | "update"; asset: string; managed: boolean; frozen?: boolean }
// source: where its versions were read ("git.larpcity.xyz"); note: why not from its first source (GitHub's legal block...).
export interface PortOffer extends PortKind { latest: string; published: string; size: number; page: string; error: string; source?: string; note?: string }
export interface FoundPort { kind: string; path: string }
export interface XboxStatus { signed_in: boolean; gamertag: string }
/** A story slot in the Xbox cloud (xbox.rs CloudSlot): title and date read from its "Save Game Header". */
export interface CloudSlot { name: string; label: string; display: string; client_file_time: string; size: number; title: string; saved: number }
/** The last upload that can be undone: `title` went up, `back_title` comes back. */
export interface XboxUndo { date: string; slot: string; label: string; title: string; back_title: string; back_saved: number }
export interface XboxCloud { gamertag: string; slots: CloudSlot[]; lock_pending: boolean; undo: XboxUndo | null; beta: boolean }
/** What Ocaso reads from a save before it goes up; `problems` empty means it can. */
export interface XboxSaveCheck { slot: string; label: string; title: string; saved: number; problems: string[] }
export interface XboxCode { user_code: string; verification_uri: string; expires_in: number }
export interface SavePlace { id: string; label: string; title_dir: string; exists: boolean; stories: number; writable: boolean }
export interface FoundSave { id: string; name: string; label: string; story: boolean; kind: string; location: string; title: string; saved: number; ok: boolean; problems: string[] }
export interface SaveScan { source: string; saves: FoundSave[]; warnings: string[] }
export interface TransferState { places: SavePlace[]; backups: { place: string; file: string; size: number }[]; xbox_downloads: string[] }
export interface PortsState { ports: PortView[]; kinds: PortKind[]; active: string; installed?: string; carried?: string[] }
export interface GameCheck { dir: string; ok: boolean; problems: string[]; notes: string[] }
export interface HeapState { nvidia: boolean; vram_mb: number; current_mb: number | null; recommended_mb: number; ok: boolean }
export interface OcasoRelease { version: string; beta: boolean; date: string; notes: string }
export interface OcasoVersions { current: string; channel: "estable" | "beta"; releases: OcasoRelease[] }
export interface ShopBuild { ports: string[]; version: string; date: string; changelog: string; url: string; sha256: string; size: number }
export interface ShopOffer {
  id: string; name: string; author: string; page: string; license: string; about: string; how: string; trainer: boolean; loader: string;
  category: string; featured: boolean; experimental: boolean; about_en: string; how_en: string; requires: string[]; conflicts: string[]; images: string[];
  build: ShopBuild; installed: string; update: boolean; versions: string[]; blocked: string;
  /** Keys it takes in the game (catalogue `hotkeys`) and the ones the port or an installed mod also use. */
  hotkeys?: string[]; clashes?: HotkeyClash[];
}
export interface ShopInstalled { id: string; name: string; version: string; trainer: boolean; when?: string }
export interface ShopPack { id: string; name: string; name_en: string; about: string; about_en: string; mods: string[]; missing: string[]; installed: number }
export interface ShopState { port_name: string; port_kind: string; offers: ShopOffer[]; packs: ShopPack[]; orphans: ShopInstalled[]; error: string }
export interface ShopHistory { when: string; action: "instalar" | "actualizar" | "volver" | "quitar"; id: string; name: string; version: string; from: string; ok: boolean; error: string }
export interface LarpSetupState { id: string; name: string; root: string; game: GameCheck | null; candidates: GameCheck[]; heap: HeapState; parts_missing?: string[]; vodka?: boolean; ready: boolean }

export interface SessionStart { profile: ProfileKey; console: string; started: string; started_ts: number; mods: string[]; safe?: boolean }
/// Why the game closed on its own (crash.rs). fixes: safe | graphics | heavy | ports | diagnose | help | mods
export interface Crash { title: string; cause: string; fixes: string[]; evidence: string[]; mods: string[] }
export interface SessionRecord {
  profile: ProfileKey; console: string; started: string; minutes: number; exit_code: number | null;
  avg_fps: number; low_fps: number; peak_vram: number | null; warnings: number; errors: number; gpu_temp_max?: number | null;
  safe?: boolean; crash?: Crash | null; verdict?: string | null;
  // The adjustment after each game (autotune.rs): absent in games before Ocaso 4.0.
  port?: string; port_version?: string; median_ms?: number | null; p99_ms?: number | null;
  hitches_50?: number; hitches_100?: number; median_fps?: number; gpu_busy?: number | null;
  vram_budget?: number | null; vram_over_target?: number | null; vram_pressure?: number | null; vram_peak_observed?: number | null;
  fps_cap?: number | null; settings_hash?: string; alerts?: string[]; diagnosis?: string; reason?: string;
}

export interface Overview {
  config: LauncherConfig; root_ok: boolean; root_error: string; build_line: string; version: string;
  game_dir: string; running_pid: number | null; session: SessionStart | null; sandbox_ready: boolean;
  port_name: string; sandbox_elsewhere: string[];
  console_mode: boolean;
  main_settings: boolean; last_session: SessionRecord | null;
}

export interface IniOption {
  section: string; key: string; value: string; title: string; about: string; values: string[];
  range: [number, number] | null; takes_effect: string; env: string | null;
}

export interface ImportPreview { path: string; prefix: string; files: number; size: number; partidas: string[]; has_profile: boolean }
export interface Slot { id: string; kind: string; name: string; version: string; size: number; modified: string; modified_ts: number }
export interface Backup { file: string; name: string; size: number; created: string; auto: boolean; label: string }

export interface ModFile { path: string; size: number; sha256: string }
export interface ModInfo { id: string; name: string; added: string; source: string; files: ModFile[]; loadable: string[] }
export interface ModsState {
  library: { info: ModInfo; main: boolean; sandbox: boolean; coop: boolean }[];
  other_locations: { path: string; files: string[]; note: string }[];
  mods_folder: string;
}

export interface Gpu { name: string; vram_mb: number; vram_used_mb: number; driver: string; temp_c: number | null }
export interface Hardware {
  cpu: string; cores: number; ram_mb: number; ram_free_mb: number; commit_limit_mb: number; commit_used_mb: number;
  os: string; host: string; gpus: Gpu[]; nvidia: boolean; rtx_gen: number | null;
}
export interface HeavyProcess { pid: number; name: string; mb: number; closable: boolean }

export interface Sample { t: string; fps: number; ms: number; gpu_ms: number; gpu_busy: number | null; draws: number; vram_used: number | null; vram_budget: number | null; shared_used: number | null }
export interface Pacing { frames: number; median: number; p95: number; p99: number; longest: number }
export interface Capability { name: string; available: boolean; detail: string }
export interface LogReport {
  found: boolean; build: string; console: string; gpu: string; shader_heap_mib: number | null; settings_line: string;
  capabilities: Capability[]; samples: Sample[]; pacing: Pacing[]; warnings: string[]; errors: string[];
  last_lines: string[]; exit_line: string; modified: string | null;
  summary: { samples: number; avg_fps: number; median_fps: number; low_fps: number; max_fps: number; avg_gpu_ms: number; avg_gpu_busy: number | null; peak_vram: number | null; vram_budget: number | null };
}

export interface Check { id: string; title: string; status: "ok" | "warn" | "fail" | "info"; detail: string; action: string | null }

export interface UpdateInfo {
  current: string; latest: string; newer: boolean; title: string; notes: string; published: string; url: string;
  asset: { name: string; browser_download_url: string; size: number } | null;
  sums: { name: string } | null;
  /** Where it is downloaded from ("git.larpcity.xyz") and why not from LarpCity's own forge ("" when it is). */
  forge?: string; note?: string;
}

export interface LaunchPlan { larp_exe: string; title: string; args: string[]; env: [string, string][]; data_dir: string; cache_dir: string; log: string }

export const api = {
  overview: () => invoke<Overview>("overview"),
  setConfig: (patch: Partial<LauncherConfig>) => invoke<LauncherConfig>("set_config", { patch }),
  launchPlan: (profile: ProfileKey) => invoke<LaunchPlan>("launch_plan", { profile }),
  // Every launch asks first whether this LarpCity has its shader cache (cacheAsk.tsx).
  /// safe: one game with no mods at all (nothing is uninstalled).
  play: async (profile: ProfileKey, safe = false) => {
    const c = await invoke<CacheStatus>("cache_status");
    let newCache = false;
    if (!c.has_cache) {
      const a = await askNoCache(c);
      if (a === "cancel") throw t("No se ha abierto el juego.");
      if (a === "other" && c.other) await invoke("ports_activate", { id: c.other.id });
      else newCache = true;
    }
    return invoke<{ pid: number; backup: string | null; mods: string[]; power: string | null }>("play", { profile, newCache, safe });
  },
  powerStatus: () => invoke<PowerStatus>("power_status"),
  discordState: () => invoke<DiscordState>("discord_state"),
  discordSet: (config: DiscordConfig) => invoke<DiscordState>("discord_set", { config }),
  sessions: () => invoke<SessionRecord[]>("sessions"),
  getSettings: (profile: ProfileKey) => invoke<IniOption[]>("get_settings", { profile }),
  setSettings: (profile: ProfileKey, changes: Record<string, string>) => invoke<number>("set_settings", { profile, changes }),
  getOptions: () => invoke<{ frame_rate: string; stream_budget: string }>("get_options"),
  setOptions: (frameRate: string, streamBudget: string) => invoke<void>("set_options", { frameRate, streamBudget }),
  getControls: () => invoke<[string, string][]>("get_controls"),
  setControls: (changes: Record<string, string>) => invoke<void>("set_controls", { changes }),
  listSlots: (profile: ProfileKey) => invoke<Slot[]>("list_slots", { profile }),
  listBackups: (profile: ProfileKey) => invoke<Backup[]>("list_backups", { profile }),
  backupNow: (profile: ProfileKey, label: string) => invoke<Backup | null>("backup_now", { profile, label }),
  restoreBackup: (profile: ProfileKey, file: string) => invoke<string>("restore_backup", { profile, file }),
  inspectImport: (path: string) => invoke<ImportPreview>("inspect_import", { path }),
  importSaves: (profile: ProfileKey, path: string) => invoke<string>("import_saves", { profile, path }),
  deleteBackup: (profile: ProfileKey, file: string) => invoke<void>("delete_backup", { profile, file }),
  initSandbox: (copySaves: boolean) => invoke<string>("init_sandbox", { copySaves }),
  onlineState: () => invoke<OnlineState>("online_state"),
  onlineInstall: (id: string) => invoke<string>("online_install", { id }),
  onlineOpen: (id: string) => invoke<string>("online_open", { id }),
  onlineSetName: (name: string) => invoke<string>("online_set_name", { name }),
  consoleSetupStatus: () => invoke<ConsoleSetupState>("console_setup_status"),
  consoleSetup: (action: "install" | "reboot" | "remove", performance?: string) => invoke<void>("console_setup", { action, performance: performance ?? null }),
  ghelperStatus: () => invoke<GHelperState>("ghelper_status"),
  benchStart: (label: string, seconds: number) => invoke<void>("bench_start", { label, seconds }),
  benchStatus: () => invoke<BenchStatus>("bench_status"),
  benchList: () => invoke<BenchResult[]>("bench_list"),
  benchDelete: (file: string) => invoke<void>("bench_delete", { file }),
  power: (action: "shutdown" | "restart" | "logoff" | string) => invoke<void>("power", { action }),
  quitConsole: () => invoke<void>("quit_console"),
  cacheExport: (dest: string) => invoke<string>("cache_export", { dest }),
  cacheInspect: (folder: string) => invoke<CacheImportPreview>("cache_inspect", { folder }),
  cacheImport: (folder: string) => invoke<string>("cache_import", { folder }),
  modsState: () => invoke<ModsState>("mods_state"),
  modsAdd: (sources: string[], name: string | null) => invoke<ModInfo>("mods_add", { sources, name }),
  modsRemove: (id: string) => invoke<void>("mods_remove", { id }),
  modsToggle: (id: string, profile: ProfileKey, on: boolean) => invoke<void>("mods_toggle", { id, profile, on }),
  shop: () => invoke<ShopState>("shop"),
  ocasoVersions: () => invoke<OcasoVersions>("ocaso_versions"),
  ocasoCheck: () => invoke<OcasoRelease | null>("ocaso_check"),
  ocasoSetChannel: (channel: "estable" | "beta") => invoke<void>("ocaso_set_channel", { channel }),
  ocasoInstall: (version: string) => invoke<void>("ocaso_install", { version }),
  shopInstall: (id: string, version?: string) => invoke<string>("shop_install", { id, version: version ?? null }),
  shopPlan: (ids: string[]) => invoke<string[]>("shop_plan", { ids }),
  shopHistory: () => invoke<ShopHistory[]>("shop_history"),
  shopImage: (page: string, url: string) => invoke<string>("shop_image", { page, url }),
  shopRemove: (id: string) => invoke<string>("shop_remove", { id }),
  hardware: () => invoke<Hardware>("hardware"),
  heavyProcesses: () => invoke<HeavyProcess[]>("heavy_processes"),
  endProcess: (pid: number) => invoke<void>("end_process", { pid }),
  /** lite: summary, last sample and last pacing line only (what «jugar» polls while playing). */
  perfReport: (lite = false) => invoke<LogReport>("perf_report", { lite }),
  diagnose: (deep: boolean) => invoke<Check[]>("diagnose", { deep }),
  pipelineCount: () => invoke<number>("pipeline_count"),
  zipLogs: () => invoke<string>("zip_logs"),
  nvProfile: () => invoke<void>("nv_profile"),
  createShortcut: () => invoke<string>("create_shortcut"),
  openFolder: (which: string) => invoke<void>("open_folder", { which }),
  updateCheck: () => invoke<UpdateInfo>("update_check"),
  updateInstall: () => invoke<string>("update_install"),
  portsList: () => invoke<PortsState>("ports_list"),
  portsAdd: (folder: string, name?: string) => invoke<PortsState>("ports_add", { folder, name: name ?? null }),
  portsActivate: (id: string) => invoke<PortsState>("ports_activate", { id }),
  portsRemove: (id: string) => invoke<PortsState>("ports_remove", { id }),
  portsRename: (id: string, name: string) => invoke<PortsState>("ports_rename", { id, name }),
  portsDetect: () => invoke<FoundPort[]>("ports_detect"),
  portsCatalog: () => invoke<PortOffer[]>("ports_catalog"),
  portsUpdate: (id: string) => invoke<string>("ports_update", { id }),
  portsOpen: (id: string) => invoke<string>("ports_open", { id }),
  portsGameDir: (id: string, dir?: string) => invoke<string>("ports_game_dir", { id, dir: dir ?? null }),
  transferState: () => invoke<TransferState>("transfer_state"),
  transferScan: (source: string) => invoke<SaveScan>("transfer_scan", { source }),
  transferPlaceSaves: (place: string) => invoke<FoundSave[]>("transfer_place_saves", { place }),
  transferImport: (source: string, place: string, picks: { id: string; to: string }[]) => invoke<string>("transfer_import", { source, place, picks }),
  transferMoveAll: (from: string, to: string) => invoke<string>("transfer_move_all", { from, to }),
  transferRestore: (place: string, file: string) => invoke<string>("transfer_restore", { place, file }),
  transferPs5: (path: string) => invoke<string>("transfer_ps5", { path }),
  inappSite: (site: "garlicsaves" | "microsoft") => invoke<void>("inapp_site", { site }),
  xboxStatus: () => invoke<XboxStatus>("xbox_status"),
  xboxLogin: () => invoke<XboxCode>("xbox_login"),
  xboxLogout: () => invoke<void>("xbox_logout"),
  xboxDownload: () => invoke<string>("xbox_download"),
  xboxCloudSlots: () => invoke<XboxCloud>("xbox_cloud_slots"),
  /** `source`: "place:<id>" or a folder or zip, as transferScan takes it. */
  xboxUploadCheck: (source: string, id: string) => invoke<XboxSaveCheck>("xbox_upload_check", { source, id }),
  xboxUpload: (source: string, id: string, slot: string) => invoke<string>("xbox_upload", { source, id, slot }),
  xboxUndo: () => invoke<string>("xbox_undo"),
  xboxCancel: () => invoke<void>("xbox_cancel"),
  xboxReleaseLock: () => invoke<string>("xbox_release_lock"),
  portsLatest: () => invoke<UpdateInfo>("ports_latest"),
  portsInstall: (kind: string, parent: string) => invoke<PortsState>("ports_install", { kind, parent }),
  gameFind: () => invoke<string[]>("game_find"),
  gameSetDir: (dir: string) => invoke<string>("game_set_dir", { dir }),
  larpSetup: (id: string | null, search: boolean) => invoke<LarpSetupState>("larp_setup", { id, search }),
  larpSetupGame: (id: string | null, dir: string, activate: boolean) => invoke<LarpSetupState>("larp_setup_game", { id, dir, activate }),
  larpSetupHeap: (id: string | null, mb: number) => invoke<LarpSetupState>("larp_setup_heap", { id, mb }),
  vodkaParts: (id: string) => invoke<LarpSetupState>("vodka_parts", { id }),
};

/** "2026-12-09 19:44" (as the backend writes file times) to "09/12/2026 19:44" (day/month/year in Spanish and in en-GB). */
export function fmtStamp(s: string): string {
  const m = /^(\d{4})-(\d{2})-(\d{2})[ T](\d{2}:\d{2})/.exec(s);
  return m ? `${m[3]}/${m[2]}/${m[1]} ${m[4]}` : s;
}
export const fmtInt = (n: number) => new Intl.NumberFormat(LOCALE).format(Math.round(n));
export const fmt1 = (n: number) => new Intl.NumberFormat(LOCALE, { maximumFractionDigits: 1, minimumFractionDigits: 1 }).format(n);
export const fmtMB = (bytes: number) =>
  bytes >= 1048576 ? `${fmt1(bytes / 1048576)} MB` : `${fmtInt(Math.max(1, bytes / 1024))} KB`;
export const errText = (e: unknown) => (typeof e === "string" ? e : e instanceof Error ? e.message : JSON.stringify(e));

// ---------- Photo Mode gallery (photos.rs), saves in a cloud folder (saves.rs) and mod keys (tienda.rs) ----------

/** A Photo Mode capture: `<data>\screenshots\photo-<ms>-<pid>-<id>.png` of a port and profile. */
export interface Photo { path: string; name: string; size: number; taken: string; taken_ts: number; width: number; height: number; port_id: string; port_name: string; profile: ProfileKey }
export interface PhotoPlace { port_id: string; port_name: string; profile: ProfileKey; dir: string; exists: boolean; count: number; bytes: number }
export interface PhotoGallery { places: PhotoPlace[]; photos: Photo[] }

export interface CloudSuggestion { name: string; path: string }
export interface CloudView {
  folder: string; keep: number; last_copy: string; last_copy_at: string; last_error: string; folder_ok: boolean; target: string;
  suggestions: CloudSuggestion[]; copies: Backup[];
}

export interface ModKeys { id: string; name: string; keys: string[] }
export interface HotkeyClash { key: string; name: string; with: string; what: string; port: boolean }
export interface KeyChange { id: string; name: string; current: string; suggested: string; files: string[] }
export interface HotkeyReport { port_kind: string; port_name: string; port_keys: [string, string][]; mods: ModKeys[]; clashes: HotkeyClash[]; achievements: KeyChange | null }

export const photosApi = {
  list: (port?: string, profile?: ProfileKey) => invoke<PhotoGallery>("photos_list", { port: port ?? null, profile: profile ?? null }),
  /** data: URL of a small copy (or a bigger one with `big`). */
  thumb: (path: string, big = false) => invoke<string>("photos_thumb", { path, big }),
  openFolder: (opts: { path?: string; dir?: string }) => invoke<void>("photos_open_folder", { path: opts.path ?? null, dir: opts.dir ?? null }),
  open: (path: string) => invoke<void>("photos_open", { path }),
  copy: (path: string) => invoke<void>("photos_copy", { path }),
  /** To the Recycle Bin, never deleted for good. */
  trash: (path: string) => invoke<void>("photos_trash", { path }),
};

export const savesCloudApi = {
  state: (profile: ProfileKey) => invoke<CloudView>("saves_cloud_state", { profile }),
  /** folder "" turns the copy off. */
  set: (profile: ProfileKey, folder: string, keep: number) => invoke<CloudView>("saves_cloud_set", { profile, folder, keep }),
  copyNow: (profile: ProfileKey) => invoke<string>("saves_cloud_copy_now", { profile }),
  restore: (profile: ProfileKey, file: string) => invoke<string>("saves_cloud_restore", { profile, file }),
};

export const hotkeysApi = {
  report: () => invoke<HotkeyReport>("shop_hotkeys"),
  setModKey: (id: string, key: string) => invoke<string>("shop_set_mod_key", { id, key }),
};

// ---------- adjustment after each game, limited power and HDR (autotune.rs, power.rs) ----------

export interface TuneChange { key: string; from: string; to: string }
/** A proposal after two games in a row with the same diagnosis. */
export interface TuneProposal {
  id: string; created: string; root: string; profile: string;
  /** "vram", "shaders", "cpu", "gpu" or "margen". */
  diagnosis: string; reason: string;
  avg_fps: number; low_fps: number; hitches: number; vram_pct: number | null;
  changes: TuneChange[];
  /** "preparar_shaders" when the answer is not a setting. */
  action: string;
}
export interface TuneApplied { id: string; when: string; root: string; profile: string; diagnosis: string; changes: TuneChange[]; auto: boolean; undone: boolean }
export type TuneMode = "proponer" | "automatico" | "apagado";
export interface TuneView { mode: TuneMode; pending: TuneProposal | null; history: TuneApplied[]; muted: string[]; last: string }
export interface PlayDay { day: string; port: string; version: string; minutes: number; sessions: number }

export interface PowerFinding { level: "warn" | "info"; code: string; text: string }
export interface GpuPower { name: string; enforced_w: number; max_w: number; default_w: number | null; draw_w: number | null; reasons: string[] }
export interface PowerLimits {
  battery: boolean; on_battery: boolean; battery_saver: boolean;
  overlay: "" | "max_eficiencia" | "max_rendimiento"; effective_mode: number | null;
  cpu_max_pct: number | null; cpu_boost: number | null; gpu: GpuPower | null; hybrid: boolean;
  findings: PowerFinding[]; limited: boolean;
}
export interface DisplayInfo { name: string; adapter: string; width: number; height: number; hdr: boolean; bits: number; min_nits: number; max_nits: number; full_frame_nits: number }
export interface HdrView { displays: DisplayInfo[]; suggestion: [string, string][]; display: string }

export const tuneApi = {
  status: () => invoke<TuneView>("autotune_status"),
  apply: (id: string) => invoke<TuneApplied>("autotune_apply", { id }),
  undo: (id: string) => invoke<number>("autotune_undo", { id }),
  dismiss: (id: string, never: boolean) => invoke<void>("autotune_dismiss", { id, never }),
  setMode: (mode: TuneMode) => invoke<void>("autotune_set_mode", { mode }),
  unmute: (diagnosis: string) => invoke<void>("autotune_unmute", { diagnosis }),
  playtime: () => invoke<PlayDay[]>("playtime_days"),
  powerLimits: () => invoke<PowerLimits>("power_limits"),
  openPowerSettings: () => invoke<void>("open_power_settings"),
  hdrSuggest: () => invoke<HdrView>("vodka_hdr_suggest"),
};
