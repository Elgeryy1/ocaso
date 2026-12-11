// Ocaso's languages. The interface is written in Spanish, and that Spanish text is the key: t("jugar")
// gives "play" in English, and a text without a translation shows in Spanish instead of breaking.
// Messages from the backend (errors, crash explanations, store notes) are built with format! in Rust;
// the English side matches them against templates ("el juego está abierto ({0}): ciérralo antes de {1}"),
// and translates what fills each hole too.
// Changing the language reloads the window, so texts computed when a module loads follow as well.

import { EN, EN_TEMPLATES } from "./i18n/en";

export type Lang = "es" | "en";
export const LANGS: { id: Lang; name: string }[] = [
  { id: "es", name: "Español" },
  { id: "en", name: "English" },
];

const KEY = "ocaso-idioma";

function detect(): Lang {
  const saved = localStorage.getItem(KEY);
  if (saved === "es" || saved === "en") return saved;
  // first start: the language of Windows; Spanish for any Spanish, English for everything else
  return (navigator.language || "es").toLowerCase().startsWith("es") ? "es" : "en";
}

export const lang: Lang = detect();
document.documentElement.lang = lang;

/** Number and date formats follow the language. */
export const LOCALE = lang === "en" ? "en-GB" : "es-ES";

export function setLang(l: Lang) {
  if (l === lang) return;
  localStorage.setItem(KEY, l);
  window.location.reload();
}

type Vars = Record<string, string | number>;
const fill = (s: string, vars?: Vars) => (vars ? s.replace(/\{(\w+)\}/g, (m, k) => (k in vars ? String(vars[k]) : m)) : s);

// Templates turned into patterns once, the first time an English text is missing.
let compiled: { re: RegExp; en: string; fixed: number }[] | null = null;
function patterns() {
  if (!compiled) {
    compiled = EN_TEMPLATES.map(([es, en]) => {
      const parts = es.split(/\{\d+\}/);
      const body = parts.map((p) => p.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("([\\s\\S]+?)");
      return { re: new RegExp(`^${body}$`), en, fixed: parts.join("").length };
    });
    // the most specific (most fixed text) first: "…antes de jugar" before "…antes de {1}"
    compiled.sort((a, b) => b.fixed - a.fixed);
  }
  return compiled;
}

function english(es: string, depth = 0): string {
  const exact = EN[es];
  if (exact !== undefined) return exact;
  const trimmed = es.trim();
  if (trimmed !== es) {
    const inner = english(trimmed, depth);
    if (inner !== trimmed) return es.replace(trimmed, inner);
  }
  if (depth > 3 || es.length > 2000) return es;
  for (const { re, en } of patterns()) {
    const m = re.exec(es);
    if (m) return en.replace(/\{(\d+)\}/g, (_, i) => english(m[Number(i) + 1] ?? "", depth + 1));
  }
  return es;
}

/** The text in the current language. `{name}` holes are filled from `vars` after translating. */
export function t(es: string, vars?: Vars): string {
  return fill(lang === "en" ? english(es) : es, vars);
}

/** Spanish or English: for the few texts that are not a plain translation (the catalogue's own about/about_en). */
export const pick = <T,>(es: T, en: T): T => (lang === "en" ? en : es);
