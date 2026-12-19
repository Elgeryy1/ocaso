// VODKA's own versions (update, go back, undo) and the check before playing it
// (src-tauri/src/vodka_update.rs).
import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { previewInvoke } from "./preview";

const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
const invoke: typeof tauriInvoke = import.meta.env.DEV && !inTauri ? (previewInvoke as typeof tauriInvoke) : tauriInvoke;

/** What a release's own notes say about the shader cache. */
export interface VodkaCache {
  /** "keeps": no shader rebuild; "once": shaders are translated again once; "partial": only the
   *  changed shaders are prepared on the first launch (VODKA 0.8.1); "unknown": the notes do not say. */
  kind: "keeps" | "once" | "partial" | "unknown";
  /** The release that says it. */
  tag: string;
  /** Its words (English, as published). */
  quote: string;
}

export interface VodkaRelease {
  tag: string;
  title: string;
  /** YYYY-MM-DD */
  published: string;
  url: string;
  /** Release notes, Markdown, as published. */
  notes: string;
  /** vodka-win64.zip, bytes. */
  size: number;
  cache: VodkaCache;
  /** Where it is downloaded from: "GitHub" or VODKA's mirror, "git.gtahub.st". */
  from?: string;
}

export interface VodkaUndo {
  from: string;
  to: string;
  when: string;
  folder: string;
  placed: string[];
  had: string[];
  retired: string[];
}

export interface VodkaVersions {
  /** "v0.7.5", or "" when unknown. */
  installed: string;
  /** Read from vodka-launcher.exe itself. */
  from_exe: boolean;
  /** The release Ocaso's VODKA support follows. */
  known: string;
  latest: VodkaRelease | null;
  newer: boolean;
  /** The releases after the installed one up to the latest, newest first. */
  between: VodkaRelease[];
  /** What updating to the latest does to the shader cache. */
  cache: VodkaCache;
  /** Download size of the latest, bytes. */
  size: number;
  /** Releases it can go back to (v0.4.15 or later, older than the installed one), newest first. */
  older: VodkaRelease[];
  /** The last version change, when it can be undone. */
  undo: VodkaUndo | null;
  /** Why GitHub could not be read ("" when it could). */
  error: string;
  /** Why the versions come from VODKA's mirror and not GitHub ("" when from GitHub). */
  note?: string;
}

export interface VodkaFinding {
  /** "block": it will not start; "warn": it starts but something will not work as set; "info". */
  level: "block" | "warn" | "info";
  code: string;
  /** Spanish; pass it through t(). */
  text: string;
}

export interface VodkaPreflight {
  /** The active port is VODKA (otherwise nothing was checked). */
  vodka: boolean;
  installed: string;
  known: string;
  /** No "block" finding. */
  ok: boolean;
  /** Blocks first, then warnings, then notes. */
  findings: VodkaFinding[];
}

export const vodkaUpdateApi = {
  versions: (id: string) => invoke<VodkaVersions>("vodka_versions", { id }),
  /** Newer or older; progress comes as the "vodka-update-progress" event: [done, total, stage]. */
  installVersion: (id: string, tag: string) => invoke<string>("vodka_install_version", { id, tag }),
  undo: (id: string) => invoke<string>("vodka_undo", { id }),
  /** The check before playing the active port; profile "main" | "sandbox" | "coop", "main" when left out. */
  preflight: (profile?: string) => invoke<VodkaPreflight>("vodka_preflight", { profile: profile ?? null }),
};
