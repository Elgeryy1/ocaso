import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { previewInvoke } from "./preview";

// VODKA's shader cache, diagnosis, safe mode and settings migration (shaders.rs, vodka_diag.rs).
// Same switch as api.ts: in a plain browser during development, the preview answers.
const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
const invoke: typeof tauriInvoke = import.meta.env.DEV && !inTauri ? (previewInvoke as typeof tauriInvoke) : tauriInvoke;

export interface PackAudit {
  dir: string; exists: boolean; found: number; expected: number; missing: string[]; orphan_sidecars: string[];
  foreign: string[]; foreign_dxil: number; victory_marker: boolean; retired: string[]; fingerprint: string | null;
  verdict: "ok" | "sin_carpeta" | "ajenos" | "incompleto" | "distinto" | "sin_verificar" | "retirados" | "";
  installed_version: string;
}
export interface CacheReport {
  dir: string; exists: boolean; deep: boolean;
  shaders: { files: number; bytes: number; formats: Record<string, number>; read: number; damaged: string[]; leftovers: number };
  blobs: { files: number; bytes: number; checked: number; damaged: string[]; leftovers: number };
  warm: { name: string; records: number; ok: boolean }[];
  old_warm: number; created_ok: [string, boolean][]; drawn_listed: number | null;
  dstorage_bytes: number; images_bytes: number; total_bytes: number; reusable: boolean;
}
export interface ShaderStatus { vodka: boolean; version: string; pack_version: string; pack: PackAudit; cache: CacheReport; preparing: boolean; game_running: boolean }
export type PrepMode = "fast" | "balanced" | "full";
export interface PrepState {
  mode: string; done: number; total: number; scanning: boolean; files: number; unique: number; limit: [string, number] | null;
  summary: boolean; prepared: number; cached: number; translated: number; pipelines: number; skipped: number;
  skipped_reasons: { count: number; reason: string; examples: string }[]; wall_ms: number | null; cache_dir: string;
  cache_errors: number; failed_pipelines: number; unsupported_mesh: number; malformed: boolean; old_runtime: boolean; elapsed_ms: number; last_line: string;
}
export interface PrepResult { ok: boolean; outcome: string; exit_code: number | null; state: PrepState; log: string }
export interface RepairResult { replaced: string[]; moved: string[]; kept_in: string }

export interface Finding { id: string; severity: "fail" | "warn" | "info"; cause: string; fixes: string[]; evidence: string[]; page: string | null }
export interface MemTelemetry {
  samples: number; last_ram_mb: number | null; last_committed_mb: number | null; last_pc_ram_free_mb: number | null; last_pc_commit_free_mb: number | null;
  max_ram_mb: number | null; max_committed_mb: number | null; min_pc_ram_free_mb: number | null; min_pc_commit_free_mb: number | null; card_mb: number | null; budget_mb: number | null;
}
export interface MemoryFacts {
  ram_mb: number; ram_free_mb: number; commit_limit_mb: number; commit_used_mb: number; pagefile: string; pagefile_mb: number | null;
  gpus: [string, number, number][]; cache_free_mb: number | null; system_free_mb: number | null;
}
export interface VodkaDiagnosis {
  vodka: boolean; log_found: boolean; log_modified: string | null; crash: { unix: number; pid: number; text: string } | null; crash_count: number;
  findings: Finding[]; telemetry: MemTelemetry | null; memory: MemoryFacts; memory_findings: Finding[];
}
export interface SettingMove { key: string; from: string; to: string; status: "copiar" | "igual" | "no_existe" | "no_valido" }
export interface Migration { from_name: string; to_name: string; moves: SettingMove[]; only_target: string[] }


export const vodkaTools = {
  shaderStatus: (deep = false) => invoke<ShaderStatus>("vodka_shader_status", { deep }),
  shaderPrepare: (mode: PrepMode) => invoke<PrepResult>("vodka_shader_prepare", { mode }),
  shaderCancel: () => invoke<boolean>("vodka_shader_cancel"),
  shaderRepair: (zip: string | null) => invoke<RepairResult>("vodka_shader_repair", { zip }),
  diagnosis: (code?: number | null) => invoke<VodkaDiagnosis>("vodka_diagnosis", { code: code == null ? null : code >>> 0 }),
  settingsCompare: (from: string) => invoke<Migration>("vodka_settings_compare", { from }),
  settingsMigrate: (from: string, keys: string[]) => invoke<number>("vodka_settings_migrate", { from, keys }),
  /** null while the pre-launch check does not exist (or fails): the panel stays hidden. */
};

export const mb = (n: number | null | undefined) => (n == null ? "—" : n >= 4096 ? `${(n / 1024).toFixed(1)} GB` : `${Math.round(n)} MB`);
