import { useEffect, useMemo, useRef, useState } from "react";
import { api, IniOption } from "./api";
import { Icon } from "./icons";
import { t } from "./i18n";

// Find an Ocaso setting by its name or what it does, and go to its page (and its section, when it
// has one). The F10 options of settings.ini join the list the first time the box is used.

type Entry = { label: string; about: string; page: string; anchor?: string };

const PAGE_NAME: Record<string, string> = {
  jugar: t("jugar"), online: "online", traer: t("traer partida"), ports: t("ports"), tienda: t("tienda"), ayuda: t("ayuda"),
  graficos: t("gráficos"), runtimes: t("componentes"), controles: t("controles"), mods: t("mods"), partidas: t("partidas"), rendimiento: t("rendimiento"),
  diagnostico: t("diagnóstico"), actualizar: t("actualizar"), ajustes: t("ajustes"),
};

const ENTRIES: Entry[] = [
  { label: t("consola que ve el juego"), about: t("Series X o Series S: cuánto pide a la gráfica"), page: "jugar" },
  { label: t("cómo juegas"), about: t("mando, teclado y ratón o los dos"), page: "jugar" },
  { label: t("Iconos de botones"), about: t("Xbox, PlayStation o teclas"), page: "jugar" },
  { label: t("copia de partidas antes de jugar"), about: t("guardar las partidas antes de cada partida"), page: "jugar" },
  { label: t("salida HDR10"), about: t("alto rango dinámico"), page: "jugar" },
  { label: t("ver el vídeo de inicio"), about: t("saltar la intro"), page: "jugar" },
  { label: t("sin mods"), about: t("modo seguro: una partida sin mods ni opciones experimentales"), page: "jugar" },
  { label: t("sandbox"), about: t("perfil aparte con sus propias partidas y mods"), page: "jugar" },
  { label: t("gráficos"), about: t("escalado, generación de fotogramas, Frame Warp, Neural Rendering, límite de fps"), page: "graficos" },
  { label: t("componentes"), about: "DLSS, FSR, XeSS, Streamline", page: "runtimes" },
  { label: t("controles"), about: t("teclas y botones"), page: "controles" },
  { label: t("copias de seguridad"), about: t("copias de partidas, restaurar"), page: "partidas", anchor: "sv-backups" },
  { label: t("traer los ajustes de otro port"), about: t("copiar settings.ini de LarpCity a VODKA o al revés"), page: "partidas", anchor: "sv-carry" },
  { label: t("shaders de VODKA"), about: t("caché de shaders, shader-replace, preparar y reparar"), page: "diagnostico", anchor: "vk-shaders" },
  { label: t("preparar shaders"), about: t("compilar la caché antes de jugar"), page: "diagnostico", anchor: "vk-shaders" },
  { label: t("memoria del PC para VODKA"), about: t("RAM, archivo de paginación, memoria de vídeo"), page: "diagnostico", anchor: "vk-mem" },
  { label: t("pasar la caché de shaders a otro PC"), about: t("exportar o importar la caché"), page: "diagnostico", anchor: "dg-cache" },
  { label: t("zip de logs para un aviso"), about: t("informe para pedir ayuda"), page: "diagnostico" },
  { label: t("lo que más memoria usa ahora"), about: t("qué programas gastan memoria, cerrarlos"), page: "rendimiento", anchor: "pf-procs" },
  { label: t("tu equipo"), about: t("procesador, RAM, gráfica"), page: "rendimiento", anchor: "pf-hw" },
  { label: t("idioma"), about: t("español o inglés"), page: "ajustes", anchor: "ls-lang" },
  { label: t("modo"), about: t("fácil o experto"), page: "ajustes", anchor: "ls-mode" },
  { label: t("Copias automáticas que se guardan por perfil"), about: t("cuántas copias guardar"), page: "ajustes", anchor: "ls-safe" },
  { label: t("escritorio"), about: t("acceso directo"), page: "ajustes", anchor: "ls-shortcut" },
  { label: t("modo portátil"), about: t("batería y temperatura"), page: "ajustes", anchor: "ls-laptop" },
  { label: "Discord", about: t("mostrar a qué juegas"), page: "ajustes", anchor: "ls-discord" },
  { label: t("ports"), about: t("instalar, actualizar o cambiar de LarpCity o VODKA"), page: "ports" },
  { label: "online", about: t("jugar con más gente en servidores"), page: "online" },
  { label: t("tienda"), about: t("instalar mods"), page: "tienda" },
];

// Accents and case do not matter: "grafica" finds "gráfica".
const fold = (s: string) => s.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();

export function SettingsSearch() {
  const [q, setQ] = useState("");
  const [f10, setF10] = useState<IniOption[] | null>(null);
  const asked = useRef(false);

  useEffect(() => {
    if (!q || asked.current) return;
    asked.current = true;
    api.getSettings("main").then(setF10).catch(() => setF10([]));
  }, [q]);

  const all = useMemo<Entry[]>(() => [
    ...ENTRIES,
    ...(f10 ?? []).map((o) => ({ label: o.title || o.key, about: `${o.key}${o.about ? " · " + o.about : ""}`, page: "graficos" })),
  ], [f10]);

  const words = fold(q).split(/\s+/).filter(Boolean);
  const hits = words.length ? all.filter((e) => { const h = fold(`${e.label} ${e.about} ${PAGE_NAME[e.page] ?? ""}`); return words.every((w) => h.includes(w)); }).slice(0, 8) : [];

  function go(e: Entry) {
    setQ("");
    window.location.hash = e.page;
    if (e.anchor) window.setTimeout(() => document.getElementById(e.anchor!)?.scrollIntoView({ block: "start" }), 250);
  }

  return (
    <div role="search">
      <label className="field">
        <span className="visually-hidden">{t("Buscar un ajuste")}</span>
        <input className="input" type="search" placeholder={t("buscar un ajuste")} value={q} onChange={(e) => setQ(e.target.value)}
          onKeyDown={(e) => { if (e.key === "Enter" && hits[0]) go(hits[0]); if (e.key === "Escape") setQ(""); }} />
      </label>
      {words.length ? (
        <ul aria-label={t("Resultados")} style={{ listStyle: "none", margin: "var(--s-2xs) 0 0", padding: 0, display: "grid", gap: "var(--s-3xs)" }}>
          {hits.length ? hits.map((e, i) => (
            <li key={e.page + e.label + i}>
              <a href={`#${e.page}`} className="rail__link" style={{ whiteSpace: "normal", minHeight: "auto", paddingBlock: "var(--s-2xs)", fontSize: "var(--t-sm)" }} title={e.about} onClick={(ev) => { ev.preventDefault(); go(e); }}>
                <Icon name={e.page} />
                <span>{e.label} <span className="muted">· {PAGE_NAME[e.page]}</span></span>
              </a>
            </li>
          )) : <li className="muted">{t("Ningún ajuste se llama así.")}</li>}
        </ul>
      ) : null}
    </div>
  );
}
