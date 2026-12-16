import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, Overview, PROFILE_LABEL } from "./api";
import { Play } from "./pages/Play";
import { PlayEasy } from "./pages/PlayEasy";
import { Online } from "./pages/Online";
import { ConsoleHome, PowerMenu } from "./pages/ConsoleHome";
import { startGamepad } from "./gamepad";
import { Graphics } from "./pages/Graphics";
import { Runtimes } from "./pages/Runtimes";
import { Controls } from "./pages/Controls";
import { Mods } from "./pages/Mods";
import { Tienda } from "./pages/Tienda";
import { Saves } from "./pages/Saves";
import { Performance } from "./pages/Performance";
import { Diagnostics } from "./pages/Diagnostics";
import { Updates } from "./pages/Updates";
import { LauncherSettings } from "./pages/LauncherSettings";
import { Ports } from "./pages/Ports";
import { Help } from "./pages/Help";
import { Transfer } from "./pages/Transfer";
import { Wizard } from "./pages/Wizard";
import { Icon } from "./icons";
import { UpdateBanner, useSelfUpdate } from "./selfupdate";
import { Button, Notice, Skeleton } from "./ui";
import mark from "./assets/mark.svg";
import { CacheAsk } from "./cacheAsk";
import { ConfirmHost } from "./confirm";
import { SettingsSearch } from "./SettingsSearch";
import { t } from "./i18n";

type Page = { id: string; label: string; expert?: boolean; console?: boolean };
const PAGES: Page[] = [
  { id: "inicio", label: t("inicio"), console: true },
  { id: "jugar", label: t("jugar") },
  { id: "online", label: "online" },
  { id: "traer", label: t("traer partida") },
  { id: "ports", label: t("ports") },
  { id: "tienda", label: t("tienda") },
  { id: "ayuda", label: t("ayuda") },
  { id: "graficos", label: t("gráficos"), expert: true },
  { id: "runtimes", label: t("componentes"), expert: true },
  { id: "controles", label: t("controles"), expert: true },
  { id: "mods", label: t("mods"), expert: true },
  { id: "partidas", label: t("partidas"), expert: true },
  { id: "rendimiento", label: t("rendimiento"), expert: true },
  { id: "diagnostico", label: t("diagnóstico"), expert: true },
  { id: "actualizar", label: t("actualizar el port"), expert: true },
  { id: "ajustes", label: t("ajustes") },
];
// Old links (#launcher) still land somewhere sensible.
const ALIASES: Record<string, string> = { launcher: "ajustes", coop: "online" };

// The console shell opens Ocaso with --console; the page knows before the first overview.
const CONSOLE_START = new URLSearchParams(window.location.search).has("consola");

function hashPage(): string {
  const h = window.location.hash.replace(/^#\/?/, "").split("?")[0];
  const id = ALIASES[h] ?? h;
  return PAGES.some((p) => p.id === id) ? id : CONSOLE_START ? "inicio" : "jugar";
}

export default function App() {
  const [page, setPage] = useState(hashPage());
  const [ov, setOv] = useState<Overview | null>(null);
  const [ovError, setOvError] = useState<string | null>(null);
  const [powerOpen, setPowerOpen] = useState(false);
  const [wizard, setWizard] = useState(false);
  const [alert, setAlert] = useState<string | null>(null);
  const consoleMode = !!ov?.console_mode;
  const expert = ov?.config.mode === "experto" || consoleMode;
  const su = useSelfUpdate(!CONSOLE_START);

  // The poll brings the same overview most of the time: only a change re-renders the page.
  const last = useRef("");
  const refresh = useCallback(() => {
    api.overview().then((o) => {
      const json = JSON.stringify(o);
      if (json !== last.current) { last.current = json; setOv(o); }
      setOvError(null);
    }).catch((e) => setOvError(String(e)));
  }, []);

  const visible = PAGES.filter((p) => (p.console ? consoleMode : true) && (!p.expert || expert));

  useEffect(() => {
    refresh();
    // No polling while the window is hidden (minimised, or behind the game in console mode).
    const iv = window.setInterval(() => { if (!document.hidden) refresh(); }, 4000);
    const onVisible = () => { if (!document.hidden) refresh(); };
    document.addEventListener("visibilitychange", onVisible);
    const onHash = () => {
      setPage(hashPage());
      window.scrollTo(0, 0);
      // Focus the new section's heading once it renders, so keyboard and screen reader users land on it.
      window.requestAnimationFrame(() => document.querySelector<HTMLElement>(".stage h1")?.focus({ preventScroll: true }));
    };
    window.addEventListener("hashchange", onHash);
    const un1 = listen("game-started", refresh).catch(() => () => undefined);
    const un2 = listen("game-exited", refresh).catch(() => () => undefined);
    const un3 = listen<number>("gpu-hot", (e) => setAlert(t("Tu gráfica está a {temp} °C. Si el portátil va justo, prueba el perfil rendimiento o un sitio más fresco.", { temp: Math.round(e.payload) }))).catch(() => () => undefined);
    return () => {
      un3.then((f) => f());
      window.clearInterval(iv);
      document.removeEventListener("visibilitychange", onVisible);
      window.removeEventListener("hashchange", onHash);
      un1.then((f) => f());
      un2.then((f) => f());
    };
  }, [refresh]);

  const running = !!ov?.running_pid;

  useEffect(() => {
    document.documentElement.classList.toggle("is-console", consoleMode);
    if (consoleMode && !window.location.hash) window.location.hash = "inicio";
  }, [consoleMode]);

  useEffect(() => startGamepad({
    back: () => { window.location.hash = consoleMode ? "inicio" : "jugar"; },
    start: () => setPowerOpen(true),
    section: (step) => {
      const ids = visible.map((p) => p.id);
      const i = ids.indexOf(hashPage());
      window.location.hash = ids[(i + step + ids.length) % ids.length];
    },
  }), [consoleMode, expert]); // eslint-disable-line react-hooks/exhaustive-deps

  // A page hidden by easy mode (an old bookmark, a link) still opens; it just is not in the menu.
  const showWizard = !!ov && !consoleMode && (wizard || !ov.config.onboarded);
  if (showWizard) {
    return (
      <>
        <Wizard ov={ov} refresh={refresh} onDone={() => { setWizard(false); window.location.hash = "jugar"; }} />
        <ConfirmHost />
      </>
    );
  }

  const needsRoot = !!ov && !ov.root_ok && !["ports", "ajustes", "ayuda"].includes(page);
  const home = consoleMode ? "#inicio" : "#jugar";

  return (
    <div className="shell">
      <CacheAsk />
      <ConfirmHost />
      <aside className="rail">
        <a className="wordmark" href={home} aria-label={t("Ocaso, inicio")}>
          <img className="wordmark__mark" src={mark} width={44} height={44} alt="" />
          <span className="wordmark__text">
            <span className="wordmark__name">ocaso</span>
            <span className="wordmark__sub">{ov?.port_name === "VODKA" ? "VODKA" : ov?.version ? `LarpCity ${ov.version}` : t("para LarpCity")}</span>
          </span>
        </a>
        {!consoleMode ? <SettingsSearch /> : null}
        <nav className="rail__nav" aria-label={t("Secciones")}>
          {visible.map((p, n) => (
            <div key={p.id} style={{ display: "contents" }}>
              {p.expert && !visible[n - 1]?.expert ? <span className="rail__label">{t("experto")}</span> : null}
              <a href={`#${p.id}`} className="rail__link" aria-current={page === p.id ? "page" : undefined}>
                <Icon name={p.id} />
                <span>{p.label}</span>
              </a>
            </div>
          ))}
        </nav>
        <div className="rail__foot">
          <div className="rail__status" role="status">
            {running ? (
              <span className="state state--live">{ov?.session ? t("● en juego, {profile}", { profile: t(PROFILE_LABEL[ov.session.profile] ?? "historia") }) : t("● en juego")}</span>
            ) : (
              <span className="state">{t("juego cerrado")}</span>
            )}
          </div>
          {consoleMode ? <Button kind="quiet" onClick={() => setPowerOpen(true)}>{t("apagar o salir")}</Button> : null}
        </div>
      </aside>

      <main className="stage" id="contenido">
        {ov ? <UpdateBanner su={su} running={running} /> : null}
        {alert ? <Notice tone="warn"><span>{alert}</span> <Button kind="quiet" onClick={() => setAlert(null)}>{t("vale")}</Button></Notice> : null}
        {ovError ? <Notice tone="error">{t("No se pudo leer el estado de Ocaso: {err}", { err: t(ovError) })}</Notice> : null}
        {!ov ? (
          <Skeleton rows={6} />
        ) : needsRoot ? (
          <div className="empty">
            <h1 tabIndex={-1}>{t("Falta LarpCity")}</h1>
            <p>{t(ov.root_error || "Ocaso no encuentra el programa que hace funcionar el juego.")} {t("Te lo puedo encontrar o descargar.")}</p>
            <div className="row">
              <Button kind="primary" onClick={() => setWizard(true)}>{t("arreglarlo con el asistente")}</Button>
              <a className="btn btn--secondary" href="#ports"><span>{t("ir a ports")}</span></a>
            </div>
          </div>
        ) : (
          <>
            {page === "inicio" && <ConsoleHome ov={ov} refresh={refresh} openPower={() => setPowerOpen(true)} />}
            {page === "jugar" && (expert ? <Play ov={ov} refresh={refresh} /> : <PlayEasy ov={ov} refresh={refresh} />)}
            {page === "online" && <Online ov={ov} refresh={refresh} />}
            {page === "ports" && <Ports ov={ov} refresh={refresh} />}
            {page === "ayuda" && <Help ov={ov} refresh={refresh} />}
            {page === "traer" && <Transfer ov={ov} refresh={refresh} />}
            {page === "graficos" && <Graphics running={running} />}
            {page === "runtimes" && <Runtimes running={running} />}
            {page === "controles" && <Controls running={running} />}
            {page === "mods" && <Mods running={running} />}
          {page === "tienda" && <Tienda running={running} />}
            {page === "partidas" && <Saves ov={ov} refresh={refresh} />}
            {page === "rendimiento" && <Performance running={running} consoleMode={consoleMode} />}
            {page === "diagnostico" && <Diagnostics running={running} />}
            {page === "actualizar" && <Updates ov={ov} refresh={refresh} />}
            {page === "ajustes" && <LauncherSettings ov={ov} refresh={refresh} su={su} onWizard={() => setWizard(true)} />}
          </>
        )}
      </main>
      <PowerMenu open={powerOpen} onClose={() => setPowerOpen(false)} consoleMode={consoleMode} />
    </div>
  );
}
