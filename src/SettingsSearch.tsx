import { KeyboardEvent, useEffect, useMemo, useRef, useState } from "react";
import { api, IniOption, ShopOffer, Slot, fmtStamp } from "./api";
import { Icon, IconName } from "./icons";
import { t } from "./i18n";
import { hrefOf, sectionOf, SECTIONS } from "./nav";
import { getShop } from "./shopCache";

// The search of the top bar (Ctrl+K): a section or tab, an Ocaso setting by its name or what it
// does, a store mod you have, or one of your saves. Enter goes there (and to the setting's place
// on the page, when it has one). The F10 options of settings.ini, the mods and the saves are read
// each time it opens.

type Kind = "seccion" | "ajuste" | "mod" | "partida";
interface Entry { kind: Kind; label: string; about: string; to: string; icon: IconName; anchor?: string }

/** Opened from the search: inicio unfolds its launch options when asked for one of them. */
export const OPEN_EVENT = "ocaso-abrir";

const SETTINGS: Omit<Entry, "kind">[] = [
  { label: t("consola que ve el juego"), about: t("Series X o Series S: cuánto pide a la gráfica"), to: "inicio", icon: "opciones", anchor: "launch-opts" },
  { label: t("cómo juegas"), about: t("mando, teclado y ratón o los dos"), to: "inicio", icon: "mando", anchor: "launch-opts" },
  { label: t("Iconos de botones"), about: t("Xbox, PlayStation o teclas"), to: "inicio", icon: "mando", anchor: "launch-opts" },
  { label: t("copia de partidas antes de jugar"), about: t("guardar las partidas antes de cada partida"), to: "inicio", icon: "copias", anchor: "launch-opts" },
  { label: t("salida HDR10"), about: t("alto rango dinámico"), to: "inicio", icon: "opciones", anchor: "launch-opts" },
  { label: t("ver el vídeo de inicio"), about: t("saltar la intro"), to: "inicio", icon: "opciones", anchor: "launch-opts" },
  { label: t("sin mods"), about: t("modo seguro: una partida sin mods ni opciones experimentales"), to: "inicio", icon: "sinmods" },
  { label: t("sandbox"), about: t("perfil aparte con sus propias partidas y mods"), to: "inicio", icon: "sandbox" },
  { label: t("gráficos"), about: t("escalado, generación de fotogramas, Frame Warp, Neural Rendering, límite de fps"), to: "ajustes/graficos", icon: "graficos" },
  { label: t("componentes"), about: "DLSS, FSR, XeSS, Streamline", to: "ports/componentes", icon: "componentes" },
  { label: t("controles"), about: t("teclas y botones"), to: "ajustes/controles", icon: "controles" },
  { label: t("copias de seguridad"), about: t("copias de partidas, restaurar"), to: "partidas/copias", icon: "copias", anchor: "sv-backups" },
  { label: t("traer los ajustes de otro port"), about: t("copiar settings.ini de LarpCity a VODKA o al revés"), to: "partidas/copias", icon: "copias", anchor: "sv-carry" },
  { label: t("subir a la nube de Xbox"), about: t("llevar una partida del PC a la Xbox"), to: "partidas/subir", icon: "subir" },
  { label: t("traer partida"), about: t("desde Xbox, PS5, otro port o un zip"), to: "partidas/traer", icon: "traer" },
  { label: t("shaders de VODKA"), about: t("caché de shaders, shader-replace, preparar y reparar"), to: "ajustes/diagnostico", icon: "diagnostico", anchor: "vk-shaders" },
  { label: t("preparar shaders"), about: t("compilar la caché antes de jugar"), to: "ajustes/diagnostico", icon: "diagnostico", anchor: "vk-shaders" },
  { label: t("memoria del PC para VODKA"), about: t("RAM, archivo de paginación, memoria de vídeo"), to: "ajustes/diagnostico", icon: "diagnostico", anchor: "vk-mem" },
  { label: t("pasar la caché de shaders a otro PC"), about: t("exportar o importar la caché"), to: "ajustes/diagnostico", icon: "diagnostico", anchor: "dg-cache" },
  { label: t("zip de logs para un aviso"), about: t("informe para pedir ayuda"), to: "ajustes/diagnostico", icon: "informe" },
  { label: t("lo que más memoria usa ahora"), about: t("qué programas gastan memoria, cerrarlos"), to: "ajustes/rendimiento", icon: "rendimiento", anchor: "pf-procs" },
  { label: t("tu equipo"), about: t("procesador, RAM, gráfica"), to: "ajustes/rendimiento", icon: "rendimiento", anchor: "pf-hw" },
  { label: t("idioma"), about: t("español o inglés"), to: "ajustes", icon: "ajustes", anchor: "ls-you" },
  { label: t("modo"), about: t("fácil o experto"), to: "ajustes", icon: "ajustes", anchor: "ls-you" },
  { label: t("tema"), about: t("claro, oscuro o según la hora; cielo animado"), to: "ajustes", icon: "sol", anchor: "ls-you" },
  { label: t("Copias automáticas que se guardan por perfil"), about: t("cuántas copias guardar"), to: "ajustes", icon: "copias", anchor: "ls-safe" },
  { label: t("escritorio"), about: t("acceso directo"), to: "ajustes", icon: "ajustes", anchor: "ls-shortcut" },
  { label: t("modo portátil"), about: t("batería y temperatura"), to: "ajustes", icon: "ajustes", anchor: "ls-laptop" },
  { label: "Discord", about: t("mostrar a qué juegas"), to: "ajustes", icon: "online", anchor: "ls-discord" },
  { label: t("ports"), about: t("instalar, actualizar o cambiar de LarpCity o VODKA"), to: "ports", icon: "ports" },
  { label: "online", about: t("jugar con más gente en servidores"), to: "online", icon: "online" },
  { label: t("tienda"), about: t("instalar mods"), to: "tienda", icon: "tienda" },
];

// Every section and tab, by name.
const PLACES: Entry[] = SECTIONS.flatMap((s) => [
  { kind: "seccion" as const, label: s.label, about: s.line ?? "", to: hrefOf(s.id).slice(1), icon: s.icon },
  ...(s.tabs ?? []).slice(1).map((x) => ({ kind: "seccion" as const, label: `${s.label} · ${x.label}`, about: "", to: hrefOf(s.id, x.id).slice(1), icon: x.icon })),
]);

const GROUP: Record<Kind, string> = { seccion: t("secciones"), ajuste: t("ajustes"), mod: t("tus mods"), partida: t("tus partidas") };

// Accents and case do not matter: "grafica" finds "gráfica".
const fold = (s: string) => s.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();

const where = (to: string) => {
  const [sec, tab] = to.split("?")[0].split("/");
  const s = sectionOf(sec);
  const x = s?.tabs?.find((y) => y.id === tab);
  return s ? (x ? `${s.label} · ${x.label}` : s.label) : "";
};

export function CommandPalette({ open, onClose, port }: { open: boolean; onClose: () => void; port: string }) {
  const ref = useRef<HTMLDialogElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const [q, setQ] = useState("");
  const [sel, setSel] = useState(0);
  const [f10, setF10] = useState<IniOption[]>([]);
  const [mods, setMods] = useState<ShopOffer[]>([]);
  const [saves, setSaves] = useState<Slot[]>([]);

  useEffect(() => {
    const d = ref.current;
    if (!d) return;
    if (open && !d.open) {
      setQ("");
      setSel(0);
      d.showModal();
      input.current?.focus();
      api.getSettings("main").then(setF10).catch(() => undefined);
      getShop(port).then((s) => setMods(s.offers.filter((o) => o.installed))).catch(() => undefined);
      api.listSlots("main").then((s) => setSaves(s.filter((x) => x.kind === "partida"))).catch(() => undefined);
    }
    if (!open && d.open) d.close();
  }, [open]); // eslint-disable-line react-hooks/exhaustive-deps

  const all = useMemo<Entry[]>(() => [
    ...PLACES,
    ...SETTINGS.map((e) => ({ ...e, kind: "ajuste" as const })),
    ...f10.map((o) => ({ kind: "ajuste" as const, label: o.title || o.key, about: `${o.key}${o.about ? " · " + o.about : ""}`, to: "ajustes/graficos", icon: "graficos" as const })),
    ...mods.map((o) => ({ kind: "mod" as const, label: o.name, about: o.update ? t("hay versión nueva: {v}", { v: o.build.version }) : o.installed, to: `tienda?mod=${encodeURIComponent(o.id)}`, icon: "tienda" as const })),
    ...saves.map((s) => ({ kind: "partida" as const, label: s.name || s.id, about: fmtStamp(s.modified), to: "partidas", icon: "partidas" as const })),
  ], [f10, mods, saves]);

  const words = fold(q).split(/\s+/).filter(Boolean);
  const hits = useMemo(() => {
    if (!words.length) return PLACES.filter((e) => !e.label.includes("·"));
    const found = all.filter((e) => { const h = fold(`${e.label} ${e.about} ${where(e.to)}`); return words.every((w) => h.includes(w)); });
    // What has the words in its name goes first (the group of the best one leads), then the rest
    // grouped in a fixed order; at most 14.
    const named = (e: Entry) => { const l = fold(e.label); return words.every((w) => l.includes(w)) ? (l.startsWith(words[0]) ? 2 : 1) : 0; };
    const order: Kind[] = ["seccion", "ajuste", "mod", "partida"];
    const best = [...found].sort((x, y) => named(y) - named(x))[0];
    const kinds = best ? [best.kind, ...order.filter((k) => k !== best.kind)] : order;
    return kinds.flatMap((k) => found.filter((e) => e.kind === k).sort((x, y) => named(y) - named(x))).slice(0, 14);
  }, [all, q]); // eslint-disable-line react-hooks/exhaustive-deps
  const cur = Math.min(sel, Math.max(0, hits.length - 1));

  function go(e: Entry) {
    onClose();
    window.location.hash = e.to;
    if (e.anchor) {
      const anchor = e.anchor;
      window.setTimeout(() => {
        window.dispatchEvent(new CustomEvent(OPEN_EVENT, { detail: anchor }));
        document.getElementById(anchor)?.scrollIntoView({ block: "start" });
      }, 250);
    }
  }

  const keys = (e: KeyboardEvent) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const n = hits.length;
      if (!n) return;
      const next = (cur + (e.key === "ArrowDown" ? 1 : -1) + n) % n;
      setSel(next);
      document.getElementById(`pal-${next}`)?.scrollIntoView({ block: "nearest" });
    } else if (e.key === "Enter" && hits[cur]) {
      e.preventDefault();
      go(hits[cur]);
    }
  };

  return (
    <dialog ref={ref} className="palette" aria-label={t("Buscar en Ocaso")} onClose={onClose}
      onClick={(e) => { if (e.target === ref.current) onClose(); }}>
      <div className="palette__search">
        <Icon name="buscar" />
        <input ref={input} type="search" role="combobox" aria-expanded="true" aria-controls="pal-list" aria-autocomplete="list"
          aria-activedescendant={hits.length ? `pal-${cur}` : undefined} aria-label={t("Buscar un ajuste, un mod o una partida")}
          placeholder={t("buscar un ajuste, un mod o una partida")} value={q} onChange={(e) => { setQ(e.target.value); setSel(0); }} onKeyDown={keys} />
      </div>
      <ul className="palette__list" id="pal-list" role="listbox" aria-label={words.length ? t("Resultados") : t("secciones")}>
        {hits.length ? hits.map((e, i) => (
          <li key={e.kind + e.to + e.label + i} role="presentation">
            {i === 0 || hits[i - 1].kind !== e.kind ? <div className="palette__group" role="presentation">{GROUP[e.kind]}</div> : null}
            <div id={`pal-${i}`} role="option" aria-selected={i === cur} className="palette__item" onMouseMove={() => setSel(i)} onClick={() => go(e)}>
              <span className="card__icon" aria-hidden="true"><Icon name={e.icon} size="sm" /></span>
              <span><span className="palette__label">{e.label}</span>{e.about ? <span className="palette__about">{e.about}</span> : null}</span>
              {e.kind !== "seccion" ? <span className="palette__where">{where(e.to)}</span> : null}
            </div>
          </li>
        )) : <li className="palette__empty" role="presentation">{t("Nada se llama así. Prueba con otra palabra: «gráficos», «copia», «mando»…")}</li>}
      </ul>
      <div className="palette__foot" aria-hidden="true">
        <span><kbd>↑</kbd><kbd>↓</kbd> {t("moverse")}</span>
        <span><kbd>Enter</kbd> {t("ir")}</span>
        <span><kbd>Esc</kbd> {t("cerrar")}</span>
      </div>
    </dialog>
  );
}
