// Ocaso's map: six sections in the side rail (plus ayuda at its foot), each with its tabs. The
// address is #section/tab (#partidas/traer); the first tab of a section is just #section. The
// pages of Ocaso 3 (#jugar, #graficos, #traer…) still open, at their new place: links inside the
// app, the search and old shortcuts keep working.

import type { IconName } from "./icons";
import { t } from "./i18n";

export type SectionId = "inicio" | "ports" | "tienda" | "partidas" | "online" | "ajustes" | "ayuda";

export interface TabSpec { id: string; label: string; icon: IconName; expert?: boolean; badge?: string }
export interface SectionSpec { id: SectionId; label: string; icon: IconName; line?: string; tabs?: TabSpec[]; foot?: boolean }

export const SECTIONS: SectionSpec[] = [
  { id: "inicio", label: t("inicio"), icon: "inicio" },
  {
    id: "ports", label: t("ports"), icon: "ports",
    tabs: [
      { id: "mis", label: t("mis ports"), icon: "ports" },
      { id: "actualizar", label: t("actualizar"), icon: "actualizar", expert: true },
      { id: "componentes", label: t("componentes"), icon: "componentes", expert: true },
    ],
  },
  {
    id: "tienda", label: t("tienda"), icon: "tienda",
    tabs: [
      { id: "explorar", label: t("explorar"), icon: "explorar" },
      { id: "instalados", label: t("instalados"), icon: "instalados" },
      { id: "packs", label: t("packs"), icon: "packs" },
      { id: "historial", label: t("historial"), icon: "historial", expert: true },
    ],
  },
  {
    id: "partidas", label: t("partidas"), icon: "partidas",
    line: t("Tus partidas en cada port: traerlas de la consola y llevarlas de vuelta. Antes de cada cambio, Ocaso guarda una copia."),
    tabs: [
      { id: "mis", label: t("mis partidas"), icon: "partidas" },
      { id: "traer", label: t("traer"), icon: "traer" },
      { id: "subir", label: t("subir a Xbox"), icon: "subir", badge: "beta" },
      { id: "copias", label: t("copias"), icon: "copias", expert: true },
      // SLOT: Photos — { id: "fotos", label: t("fotos"), icon: "fotos" },
    ],
  },
  { id: "online", label: "online", icon: "online" },
  {
    id: "ajustes", label: t("ajustes"), icon: "ajustes",
    line: t("Cómo se ve Ocaso, cómo va el juego y qué hacer cuando algo falla."),
    tabs: [
      { id: "ocaso", label: "Ocaso", icon: "ocaso" },
      { id: "graficos", label: t("gráficos"), icon: "graficos", expert: true },
      { id: "controles", label: t("controles"), icon: "controles", expert: true },
      { id: "rendimiento", label: t("rendimiento"), icon: "rendimiento", expert: true },
      { id: "diagnostico", label: t("diagnóstico"), icon: "diagnostico", expert: true },
    ],
  },
  { id: "ayuda", label: t("ayuda"), icon: "ayuda", foot: true },
];

/** The pages of Ocaso 3 and where they live now. */
export const ALIASES: Record<string, string> = {
  jugar: "inicio",
  launcher: "ajustes",
  coop: "online",
  traer: "partidas/traer",
  subir: "partidas/subir",
  copias: "partidas/copias",
  graficos: "ajustes/graficos",
  controles: "ajustes/controles",
  rendimiento: "ajustes/rendimiento",
  diagnostico: "ajustes/diagnostico",
  runtimes: "ports/componentes",
  componentes: "ports/componentes",
  actualizar: "ports/actualizar",
  mods: "tienda/instalados",
};

export interface Route { section: SectionId; tab: string }

export const sectionOf = (id: string) => SECTIONS.find((s) => s.id === id);

/** Reads #section/tab (or an old name) into a route. Unknown addresses go to inicio. */
export function parseHash(hash = window.location.hash): Route {
  let h = hash.replace(/^#\/?/, "").split("?")[0];
  h = ALIASES[h] ?? h;
  const [sec, tab = ""] = h.split("/");
  const s = sectionOf(sec);
  if (!s) return { section: "inicio", tab: "" };
  const tabs = s.tabs ?? [];
  return { section: s.id, tab: tabs.some((x) => x.id === tab) ? tab : tabs[0]?.id ?? "" };
}

/** The address of a section and tab: the first tab is the section alone. */
export function hrefOf(section: SectionId, tab?: string): string {
  const s = sectionOf(section);
  if (!tab || !s?.tabs || s.tabs[0].id === tab) return `#${section}`;
  return `#${section}/${tab}`;
}

/** The tabs a player sees: easy mode hides the expert ones, unless one is open (a link to it still works). */
export function visibleTabs(s: SectionSpec, expert: boolean, open?: string): TabSpec[] {
  return (s.tabs ?? []).filter((x) => expert || !x.expert || x.id === open);
}
