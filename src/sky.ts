// The sky behind Ocaso follows the time of day: amanecer (6 to 10), tarde (10 to 17), ocaso (17 to
// 21) and noche. The theme «según la hora» (the default) is light at amanecer and tarde and dark at
// ocaso and noche; the player can also pick light, dark or whatever Windows uses. Both go on <html>
// as data-sky and data-theme, and the CSS does the rest (ocaso.css). The phase is looked at again
// every 5 minutes. index.html runs a copy of phaseAt/themeFor before the first paint, so the window
// never flashes the wrong theme: keep both in step.

export type Phase = "amanecer" | "tarde" | "ocaso" | "noche";
export type ThemePref = "auto" | "claro" | "oscuro" | "sistema";
export type Theme = "claro" | "oscuro";

const THEME_KEY = "ocaso-tema";
const MOTION_KEY = "ocaso-cielo-animado";
export const THEME_PREFS: ThemePref[] = ["auto", "claro", "oscuro", "sistema"];

// Development preview only: ?cielo=noche fixes the phase, to look at each one.
const FORCED = import.meta.env.DEV ? new URLSearchParams(location.search).get("cielo") : null;

export function phaseAt(d = new Date()): Phase {
  if (FORCED === "amanecer" || FORCED === "tarde" || FORCED === "ocaso" || FORCED === "noche") return FORCED;
  const h = d.getHours();
  return h >= 6 && h < 10 ? "amanecer" : h >= 10 && h < 17 ? "tarde" : h >= 17 && h < 21 ? "ocaso" : "noche";
}

const dark = () => typeof matchMedia === "function" && matchMedia("(prefers-color-scheme: dark)").matches;

export function themeFor(pref: ThemePref, phase: Phase): Theme {
  if (pref === "claro" || pref === "oscuro") return pref;
  if (pref === "sistema") return dark() ? "oscuro" : "claro";
  return phase === "amanecer" || phase === "tarde" ? "claro" : "oscuro";
}

function readPref(): ThemePref {
  const v = localStorage.getItem(THEME_KEY);
  return v === "claro" || v === "oscuro" || v === "sistema" ? v : "auto";
}

export interface SkyState { phase: Phase; theme: Theme; pref: ThemePref; animated: boolean }

let state: SkyState = {
  phase: phaseAt(),
  pref: readPref(),
  theme: "oscuro",
  animated: localStorage.getItem(MOTION_KEY) !== "0",
};
state.theme = themeFor(state.pref, state.phase);

const listeners = new Set<() => void>();

function apply() {
  const root = document.documentElement;
  root.dataset.sky = state.phase;
  root.dataset.theme = state.theme;
  if (state.animated) delete root.dataset.motion;
  else root.dataset.motion = "off";
  listeners.forEach((f) => f());
}

function update(patch: Partial<SkyState>) {
  const next = { ...state, ...patch };
  next.theme = themeFor(next.pref, next.phase);
  const same = next.phase === state.phase && next.theme === state.theme && next.pref === state.pref && next.animated === state.animated;
  state = next;
  if (!same) apply();
}

export const getSky = () => state;

export function subscribeSky(f: () => void): () => void {
  listeners.add(f);
  return () => { listeners.delete(f); };
}

export function setThemePref(pref: ThemePref) {
  if (pref === "auto") localStorage.removeItem(THEME_KEY);
  else localStorage.setItem(THEME_KEY, pref);
  update({ pref });
}

export function setSkyAnimated(on: boolean) {
  if (on) localStorage.removeItem(MOTION_KEY);
  else localStorage.setItem(MOTION_KEY, "0");
  update({ animated: on });
}

/** Starts following the clock and Windows' light or dark setting. Call once. */
export function startSky(): () => void {
  apply();
  const tick = () => update({ phase: phaseAt() });
  const timer = window.setInterval(tick, 5 * 60 * 1000);
  // Back from sleep or from behind the game: the hour may have changed.
  const onVisible = () => { if (!document.hidden) tick(); };
  document.addEventListener("visibilitychange", onVisible);
  const mq = typeof matchMedia === "function" ? matchMedia("(prefers-color-scheme: dark)") : null;
  const onScheme = () => update({});
  mq?.addEventListener("change", onScheme);
  return () => {
    window.clearInterval(timer);
    document.removeEventListener("visibilitychange", onVisible);
    mq?.removeEventListener("change", onScheme);
  };
}
