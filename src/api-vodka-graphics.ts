// VODKA's graphics settings, launch options, hardware profiles and runtime components
// (src-tauri/src/vodka_settings.rs, runtimes.rs, hw_profiles.rs).
import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { previewInvoke } from "./preview";
import { ProfileKey } from "./api";

const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
const invoke: typeof tauriInvoke = import.meta.env.DEV && !inTauri ? (previewInvoke as typeof tauriInvoke) : tauriInvoke;

export type Category = "pantalla" | "calidad" | "upscaling" | "frame_gen" | "latencia" | "ray_tracing" | "cpu_streaming" | "memoria" | "overlay" | "mando" | "experimental";
export const CATEGORIES: Category[] = ["pantalla", "calidad", "upscaling", "frame_gen", "latencia", "ray_tracing", "cpu_streaming", "memoria", "overlay", "mando", "experimental"];

export interface VodkaDef {
  key: string;
  category: Category;
  /** "ini": settings.ini of the profile; "launch": Ocaso's launch options, at the next start. */
  store: "ini" | "launch";
  values: string[];
  /** What "default" does: a value, "" (the game's own), "auto" (by card) or "launcher". */
  default: string;
  env: string | null;
  when: "now" | "reset" | "start";
  experimental: boolean;
  src: string;
  /** The first VODKA with the option ("" when 0.7.5 had it). */
  since?: string;
  /** Values that came later than the option: [value, release]. */
  value_since?: [string, string][];
}

export interface VodkaIssue { level: "error" | "warn" | "info"; code: string; keys: string[]; text: string }

export interface Card { vendor: string; name: string; rtx_gen: number | null; driver: number | null; driver_text: string; vram_mb: number }
export interface Machine { cpu: string; threads: number; ram_mb: number; card: Card; laptop: boolean; width: number; height: number }

export interface ProfilePlan { id: string; settings: [string, string][]; launch: [string, string][]; console: "s" | "x"; untested?: [string, string][]; notes: string[] }
export interface ProfileChange { key: string; store: "ini" | "launch"; from: string; to: string }
export interface ProfileView { plan: ProfilePlan; changes: ProfileChange[]; error: string }

export interface RuntimeNeed { id: string; title: string; why: string; ready: boolean }
export interface WarpLog { state: "running" | "failed" | "no_dll" | "seen"; lines: string[] }

export interface GraphicsView {
  defs: VodkaDef[];
  ini: Record<string, string>;
  ini_error: string;
  launch: Record<string, string>;
  console: "s" | "x";
  machine: Machine;
  issues: VodkaIssue[];
  needs: RuntimeNeed[];
  profiles: ProfileView[];
  warp: WarpLog | null;
  /** The installed VODKA ("v0.8.1"; "" when unknown) and the one Ocaso follows. */
  version?: string;
  known?: string;
  /** What Auto resolution comes to on this screen and console ("1920x1080"). */
  auto_resolution?: string;
}

/** "v0.8.1" as numbers; null when it is not a version. */
export function vodkaVersion(tag: string | undefined): [number, number, number] | null {
  const m = /^v?(\d+)\.(\d+)\.(\d+)$/.exec((tag ?? "").trim());
  return m ? [Number(m[1]), Number(m[2]), Number(m[3])] : null;
}

/** The installed VODKA is older than `want` (false when either is unknown). */
export function olderThan(installed: string | undefined, want: string | undefined): boolean {
  const a = vodkaVersion(installed), b = vodkaVersion(want);
  if (!a || !b) return false;
  for (let i = 0; i < 3; i++) if (a[i] !== b[i]) return a[i] < b[i];
  return false;
}

export interface Compat { state: "ok" | "no" | "driver" | "unknown"; reason: string }
export interface RuntimeStatus {
  id: string; title: string; version: string; folder: string;
  state: "ok" | "missing" | "partial" | "damaged";
  missing: string[]; damaged: string[]; default: boolean;
  trust: "pin" | "signed" | "nvidia" | "unsigned_pinned";
  signature: string; compat: Compat; origin: string; can_restore: boolean; source_ref: string;
}
export interface RuntimesView { card: Card; items: RuntimeStatus[]; needs: RuntimeNeed[] }

/** The size the game will show at: the screen in physical pixels. */
export function screenSize(): { width: number; height: number } {
  const r = window.devicePixelRatio || 1;
  return { width: Math.round(screen.width * r), height: Math.round(screen.height * r) };
}

export const vodkaApi = {
  graphics: (profile: ProfileKey) => {
    const { width, height } = screenSize();
    return invoke<GraphicsView>("vodka_graphics", { profile, width, height });
  },
  check: (values: Record<string, string>) => invoke<VodkaIssue[]>("vodka_check", { values }),
  setLaunch: (changes: Record<string, string>) => invoke<number>("vodka_set_launch", { changes }),
  applyProfile: (profile: ProfileKey, id: string) => {
    const { width, height } = screenSize();
    return invoke<number>("vodka_apply_profile", { profile, id, width, height });
  },
  runtimes: (profile: ProfileKey, signatures: boolean) => invoke<RuntimesView>("vodka_runtimes", { profile, signatures }),
  runtimeAction: (id: string, action: "install" | "remove" | "restore") => invoke<string>("vodka_runtime_action", { id, action }),
};
