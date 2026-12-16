// VODKA's graphics settings, launch options, hardware profiles and runtime components
// (src-tauri/src/vodka_settings.rs, runtimes.rs, hw_profiles.rs).
import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { previewInvoke } from "./preview";
import { ProfileKey } from "./api";

const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
const invoke: typeof tauriInvoke = import.meta.env.DEV && !inTauri ? (previewInvoke as typeof tauriInvoke) : tauriInvoke;

export type Category = "pantalla" | "calidad" | "upscaling" | "frame_gen" | "latencia" | "ray_tracing" | "cpu_streaming" | "memoria" | "experimental";
export const CATEGORIES: Category[] = ["pantalla", "calidad", "upscaling", "frame_gen", "latencia", "ray_tracing", "cpu_streaming", "memoria", "experimental"];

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
}

export interface VodkaIssue { level: "error" | "warn" | "info"; code: string; keys: string[]; text: string }

export interface Card { vendor: string; name: string; rtx_gen: number | null; driver: number | null; driver_text: string; vram_mb: number }
export interface Machine { cpu: string; threads: number; ram_mb: number; card: Card; laptop: boolean; width: number; height: number }

export interface ProfilePlan { id: string; settings: [string, string][]; launch: [string, string][]; console: "s" | "x"; notes: string[] }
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
