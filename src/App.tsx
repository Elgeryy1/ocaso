import { ComponentType, useCallback, useEffect, useRef, useState, useSyncExternalStore } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, fmt1, Overview, PROFILE_LABEL } from "./api";
import { Home, PowerMenu } from "./pages/Home";
import { Online } from "./pages/Online";
import { startGamepad } from "./gamepad";
import { Graphics } from "./pages/Graphics";
import { Runtimes } from "./pages/Runtimes";
import { Controls } from "./pages/Controls";
import { Mods } from "./pages/Mods";
import { ShopTab, Tienda } from "./pages/Tienda";
import { Saves } from "./pages/Saves";
import { Performance } from "./pages/Performance";
import { Diagnostics } from "./pages/Diagnostics";
import { Updates } from "./pages/Updates";
import { LauncherSettings, THEME_LABEL } from "./pages/LauncherSettings";
import { Ports } from "./pages/Ports";
import { Help } from "./pages/Help";
import { Transfer } from "./pages/Transfer";
import { XboxUpload } from "./pages/XboxUpload";
import Photos from "./pages/Photos";
import HotkeyClashes from "./pages/HotkeyClashes";
import { Wizard } from "./pages/Wizard";
import { Icon } from "./icons";
import { useSelfUpdate } from "./selfupdate";
import { Boundary, Button, InBand, Notice, PageBand, Skeleton, Sky, StatusChip, SvgDefs, TabDef } from "./ui";
import mark from "./assets/mark.svg";
import { CacheAsk } from "./cacheAsk";
import { ConfirmHost } from "./confirm";
import { CommandPalette } from "./SettingsSearch";
import { hrefOf, parseHash, Route, SECTIONS, sectionOf, visibleTabs } from "./nav";
import { useLive } from "./live";
import { getSky, setThemePref, startSky, subscribeSky, THEME_PREFS } from "./sky";
import { useShop } from "./shopCache";
import { t } from "./i18n";

// The console shell opens Ocaso with --console; the page knows before the first overview.
const CONSOLE_START = new URLSearchParams(window.location.search).has("consola");
if (CONSOLE_START) document.documentElement.classList.add("is-console");

// XboxUpload is being rewritten to find its own saves and account; until then it gets no props here.
const XboxUploadTab = XboxUpload as unknown as ComponentType;

export default function App() {
  const [route, setRoute] = useState<Route>(parseHash);
  const [ov, setOv] = useState<Overview | null>(null);
  const [ovError, setOvError] = useState<string | null>(null);
  const [powerOpen, setPowerOpen] = useState(false);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [wizard, setWizard] = useState(false);
  const [alert, setAlert] = useState<string | null>(null);
  const consoleMode = !!ov?.console_mode;
  const expert = ov?.config.mode === "experto" || consoleMode;
  const su = useSelfUpdate(!CONSOLE_START);
  const sky = useSyncExternalStore(subscribeSky, getSky);
  const running = !!ov?.running_pid;
  const live = useLive(running);
  const shop = useShop(ov?.config.active_port ?? "");
  const shopUpdates = shop?.offers.filter((o) => o.update).length ?? 0;

  useEffect(() => startSky(), []);

  // The poll brings the same overview most of the time: only a change re-renders the page.
  const last = useRef("");
  const refresh = useCallback(() => {
    api.overview().then((o) => {
      const json = JSON.stringify(o);
      if (json !== last.current) { last.current = json; setOv(o); }
      setOvError(null);
    }).catch((e) => setOvError(String(e)));
  }, []);

  // Where focus goes after the address changes: to the new section's heading, so keyboard, pad and
  // screen reader users land on it. Not when the player is moving along the tabs (Tabs says so).
  const prev = useRef(route);
  const keepFocus = useRef(false);
  useEffect(() => {
    refresh();
    // No polling while the window is hidden (minimised, or behind the game in console mode).
    const iv = window.setInterval(() => { if (!document.hidden) refresh(); }, 4000);
    const onVisible = () => { if (!document.hidden) refresh(); };
    document.addEventListener("visibilitychange", onVisible);
    const onHash = () => {
      const next = parseHash();
      const moved = next.section !== prev.current.section;
      prev.current = next;
      setRoute(next);
      if (keepFocus.current && !moved) { keepFocus.current = false; return; }
      keepFocus.current = false;
      window.scrollTo(0, 0);
      window.requestAnimationFrame(() => document.querySelector<HTMLElement>(".stage h1")?.focus({ preventScroll: true }));
    };
    window.addEventListener("hashchange", onHash);
    const un1 = listen("game-started", refresh).catch(() => () => undefined);
    const un2 = listen("game-exited", refresh).catch(() => () => undefined);
    const un3 = listen<number>("gpu-hot", (e) => setAlert(t("Tu gráfica está a {temp} °C. Si el portátil va justo, prueba el perfil rendimiento o un sitio más fresco.", { temp: Math.round(e.payload) }))).catch(() => () => undefined);
    return () => {
      window.clearInterval(iv);
      document.removeEventListener("visibilitychange", onVisible);
      window.removeEventListener("hashchange", onHash);
      un1.then((f) => f());
      un2.then((f) => f());
      un3.then((f) => f());
    };
  }, [refresh]);

  useEffect(() => {
    document.documentElement.classList.toggle("is-console", consoleMode || CONSOLE_START);
  }, [consoleMode]);

  // Ctrl+K opens the search from anywhere (not on the console: there is no keyboard).
  useEffect(() => {
    if (consoleMode) return;
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") { e.preventDefault(); setPaletteOpen(true); }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [consoleMode]);

  const section = sectionOf(route.section)!;
  const tabs = visibleTabs(section, expert, route.tab);
  useEffect(() => startGamepad({
    back: () => { if (parseHash().section !== "inicio") window.location.hash = "inicio"; },
    start: () => setPowerOpen(true),
    section: (step) => {
      const ids = SECTIONS.map((s) => s.id);
      const i = ids.indexOf(parseHash().section);
      window.location.hash = hrefOf(ids[(i + step + ids.length) % ids.length]).slice(1);
    },
    tab: (step) => {
      const r = parseHash();
      const list = visibleTabs(sectionOf(r.section)!, expert, r.tab);
      if (list.length < 2) return;
      const i = list.findIndex((x) => x.id === r.tab);
      window.location.hash = hrefOf(r.section, list[(i + step + list.length) % list.length].id).slice(1);
    },
  }), [expert]);

  const showWizard = !!ov && !consoleMode && (wizard || !ov.config.onboarded);
  if (showWizard) {
    return (
      <>
        <SvgDefs />
        <Wizard ov={ov} refresh={refresh} onDone={() => { setWizard(false); window.location.hash = "inicio"; }} />
        <ConfirmHost />
      </>
    );
  }

  const needsRoot = !!ov && !ov.root_ok && !["ports", "ajustes", "ayuda"].includes(route.section);
  const sample = live.report?.samples[live.report.samples.length - 1];
  const nextTheme = THEME_PREFS[(THEME_PREFS.indexOf(sky.pref) + 1) % THEME_PREFS.length];
  const tabDefs: TabDef[] = tabs.map((x) => ({ id: x.id, label: x.label, icon: x.icon, badge: x.badge, href: hrefOf(section.id, x.id) }));
  const updatePct = su.progress && su.progress.total ? Math.round((su.progress.done / su.progress.total) * 100) : null;

  const page = !ov ? null : (() => {
    const r = route;
    switch (r.section) {
      case "inicio": return <Home ov={ov} refresh={refresh} expert={expert} consoleMode={consoleMode} />;
      case "online": return <Online ov={ov} refresh={refresh} />;
      case "ayuda": return <Help ov={ov} refresh={refresh} />;
      case "ports":
        if (r.tab === "actualizar") return <Updates ov={ov} refresh={refresh} />;
        if (r.tab === "componentes") return <Runtimes running={running} />;
        return <Ports ov={ov} refresh={refresh} />;
      case "tienda":
        return (
          <>
            <Tienda running={running} tab={r.tab as ShopTab} />
            {r.tab === "instalados" ? <HotkeyClashes /> : null}
            {r.tab === "instalados" && expert ? <Mods running={running} /> : null}
          </>
        );
      case "partidas":
        if (r.tab === "traer") return <Transfer ov={ov} refresh={refresh} />;
        if (r.tab === "subir") return <XboxUploadTab />;
        if (r.tab === "copias") return <Saves ov={ov} refresh={refresh} part="copias" />;
        if (r.tab === "fotos") return <Photos />;
        return <Saves ov={ov} refresh={refresh} part="mis" />;
      case "ajustes":
        if (r.tab === "graficos") return <Graphics running={running} />;
        if (r.tab === "controles") return <Controls running={running} />;
        if (r.tab === "rendimiento") return <Performance running={running} consoleMode={consoleMode} />;
        if (r.tab === "diagnostico") return <Diagnostics running={running} />;
        return <LauncherSettings ov={ov} refresh={refresh} su={su} onWizard={() => setWizard(true)} />;
    }
  })();

  return (
    <div className="shell">
      <SvgDefs />
      <CacheAsk />
      <ConfirmHost />
      <aside className="rail">
        <a className="rail__home" href="#inicio" aria-label={t("Ocaso, inicio")}>
          <img className="rail__mark" src={mark} width={48} height={48} alt="" />
        </a>
        <nav className="rail__nav" aria-label={t("Secciones")}>
          {SECTIONS.filter((s) => !s.foot).map((s) => (
            <a key={s.id} href={`#${s.id}`} className="rail__link" aria-current={route.section === s.id ? "page" : undefined}>
              <Icon name={s.icon} />
              <span>{s.label}</span>
              {s.id === "tienda" && shopUpdates ? <><span className="rail__badge" aria-hidden="true" /><span className="visually-hidden">{t(", {n} actualizaciones", { n: shopUpdates })}</span></> : null}
            </a>
          ))}
        </nav>
        <div className="rail__foot">
          <div className="rail__sep" />
          {SECTIONS.filter((s) => s.foot).map((s) => (
            <a key={s.id} href={`#${s.id}`} className="rail__link" aria-current={route.section === s.id ? "page" : undefined}>
              <Icon name={s.icon} />
              <span>{s.label}</span>
            </a>
          ))}
          {consoleMode ? (
            <button type="button" className="rail__link" onClick={() => setPowerOpen(true)}>
              <Icon name="apagar" />
              <span>{t("apagar")}</span>
            </button>
          ) : null}
        </div>
      </aside>

      <main className="stage" id="contenido">
        <header className="topbar">
          {!consoleMode ? (
            <button type="button" className="palette-btn" onClick={() => setPaletteOpen(true)} aria-keyshortcuts="Control+K">
              <Icon name="buscar" size="sm" />
              <span>{t("buscar un ajuste, un mod o una partida")}</span>
              <kbd>Ctrl</kbd><kbd>K</kbd>
            </button>
          ) : null}
          <div className="topbar__end">
            {running ? (
              <StatusChip tone="live">
                {ov?.session ? t("en juego, {profile}", { profile: t(PROFILE_LABEL[ov.session.profile] ?? "historia") }) : t("en juego")}
                {sample ? <strong>{t("{fps} fps", { fps: fmt1(sample.fps) })}</strong> : null}
              </StatusChip>
            ) : (
              <StatusChip>{t("juego cerrado")}</StatusChip>
            )}
            {su.update ? (
              <StatusChip tone="update" href="#ajustes">
                {su.installing
                  ? (updatePct !== null ? t("Ocaso {version}: {pct} %", { version: su.update.version, pct: updatePct }) : t("instalando Ocaso {version}…", { version: su.update.version }))
                  : t("Ocaso {version} lista", { version: su.update.version + (su.update.beta ? " beta" : "") })}
              </StatusChip>
            ) : null}
            <button type="button" className="icon-btn" onClick={() => setThemePref(nextTheme)}
              aria-label={t("Tema: {now}. Cambiar a {next}", { now: THEME_LABEL[sky.pref], next: THEME_LABEL[nextTheme] })}
              title={t("Tema: {now}", { now: THEME_LABEL[sky.pref] })}>
              <Icon name={sky.pref === "claro" ? "sol" : sky.pref === "oscuro" ? "luna" : sky.pref === "sistema" ? "pc" : "horas"} size="sm" />
            </button>
          </div>
        </header>

        <div className="content">
          {alert ? <Notice tone="warn"><Icon name="aviso" size="sm" /><span>{alert}</span> <Button kind="quiet" onClick={() => setAlert(null)}>{t("vale")}</Button></Notice> : null}
          {ovError ? <Notice tone="error">{t("No se pudo leer el estado de Ocaso: {err}", { err: t(ovError) })}</Notice> : null}
          {!ov ? (
            <Skeleton rows={6} />
          ) : needsRoot ? (
            <section className="sky hero" aria-labelledby="root-h">
              <Sky />
              <h1 id="root-h" tabIndex={-1}>{t("Falta LarpCity")}</h1>
              <p className="hero__line">{t(ov.root_error || "Ocaso no encuentra el programa que hace funcionar el juego.")} {t("Te lo puedo encontrar o descargar.")}</p>
              <div className="hero__actions">
                <Button kind="primary" big onClick={() => setWizard(true)}>{t("arreglarlo con el asistente")}</Button>
                <a className="btn btn--secondary" href="#ports"><span>{t("ir a ports")}</span></a>
              </div>
            </section>
          ) : route.section === "inicio" ? (
            <Boundary reset={route.section}>{page}</Boundary>
          ) : (
            <>
              <PageBand title={section.label} line={section.line} tabs={tabDefs} current={route.tab} label={section.label} onTabKey={() => { keepFocus.current = true; }} />
              <InBand value={true}>
                <div className="tabpanel" key={`${route.section}/${route.tab}`} id={tabDefs.length > 1 ? "tabpanel" : undefined}
                  role={tabDefs.length > 1 ? "tabpanel" : undefined} aria-labelledby={tabDefs.length > 1 ? `tab-${route.tab}` : undefined}>
                  <Boundary reset={`${route.section}/${route.tab}`}>{page}</Boundary>
                </div>
              </InBand>
            </>
          )}
        </div>
      </main>
      {!consoleMode ? <CommandPalette open={paletteOpen} onClose={() => setPaletteOpen(false)} port={ov?.config.active_port ?? ""} /> : null}
      <PowerMenu open={powerOpen} onClose={() => setPowerOpen(false)} consoleMode={consoleMode} />
    </div>
  );
}
