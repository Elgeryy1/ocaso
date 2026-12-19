import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { api, errText, fmt1, fmtInt, fmtStamp, IniOption, Overview, PortsState, PROFILE_LABEL, ProfileKey, Slot } from "../api";
import { useShop } from "../shopCache";
import { t } from "../i18n";
import { valueLabel } from "../labels";
import { useLive } from "../live";
import { getSky, subscribeSky } from "../sky";
import { Button, Card, Field, Notice, Readout, Segmented, Select, Sky, Sparkline, Toggle, WayCard } from "../ui";
import { Icon } from "../icons";
import { CrashCard } from "./CrashCard";
import { AutotuneCard } from "../AutotuneCard";
import { PowerBanner } from "../PowerBanner";
import { CATEGORY, Picture } from "./Tienda";
import { VodkaPreflight, vodkaUpdateApi } from "../api-vodka-update";
import { OPEN_EVENT } from "../SettingsSearch";

// Inicio: where Ocaso opens, in easy mode, expert mode and on the console. The sky of the hour
// with one big «jugar», the other ways to play, how things stand (port, saves, mods) and what is
// new in the store. The launch options (console, controls, HDR…) wait folded under «jugar».

const INPUT_HINT: Record<string, string> = {
  auto: t("Mando y teclado con ratón a la vez, como viene LarpCity."),
  mnk: t("Solo teclado y ratón: el juego ignora el mando. Se aplica al arrancar."),
  pad: t("Solo mando: el juego ignora teclado y ratón. Se aplica al arrancar."),
};
const PROMPT_LABEL: Record<string, string> = { auto: t("según el mando conectado"), keys: t("teclas del teclado"), xbox: "Xbox", playstation: "PlayStation" };
const GREETING: Record<string, string> = { amanecer: t("buenos días"), tarde: t("buenas tardes"), ocaso: t("buenas tardes"), noche: t("buenas noches") };
type Msg = { tone: "ok" | "error" | "info"; text: string } | null;

export function Home({ ov, refresh, expert, consoleMode }: { ov: Overview; refresh: () => void; expert: boolean; consoleMode: boolean }) {
  const cfg = ov.config;
  const running = !!ov.running_pid;
  const isVodka = ov.port_name === "VODKA";
  const sky = useSyncExternalStore(subscribeSky, getSky);
  const live = useLive(running);
  const [slots, setSlots] = useState<Slot[] | null>(null);
  const [ports, setPorts] = useState<PortsState | null>(null);
  const shop = useShop(cfg.active_port);
  const [lastFps, setLastFps] = useState<number[]>([]);
  const [busy, setBusy] = useState<string | null>(null);
  const [msg, setMsg] = useState<Msg>(null);
  const [launchOpen, setLaunchOpen] = useState(false);
  // Expert: what is about to start, and VODKA's check before playing (shown only when it finds something).
  const [settings, setSettings] = useState<IniOption[] | null>(null);
  const [opts, setOpts] = useState<{ frame_rate: string; stream_budget: string } | null>(null);
  const [pipelines, setPipelines] = useState<number | null>(null);
  const [pre, setPre] = useState<VodkaPreflight | null>(null);
  const playBtn = useRef<HTMLDivElement>(null);

  useEffect(() => {
    api.listSlots("main").then(setSlots).catch(() => setSlots([]));
    api.portsList().then(setPorts).catch(() => setPorts(null));
    if (isVodka && !running) vodkaUpdateApi.preflight("main").then(setPre).catch(() => setPre(null));
    else setPre(null);
  }, [running, isVodka]);
  // What is about to start: read when the launch options unfold.
  useEffect(() => {
    if (!launchOpen) return;
    api.getSettings("main").then(setSettings).catch(() => setSettings([]));
    api.getOptions().then(setOpts).catch(() => setOpts(null));
    api.pipelineCount().then(setPipelines).catch(() => setPipelines(null));
  }, [launchOpen, running]);
  // The search (Ctrl+K) asks for one of the launch options.
  useEffect(() => {
    const onOpen = (e: Event) => { if ((e as CustomEvent<string>).detail === "launch-opts") setLaunchOpen(true); };
    window.addEventListener(OPEN_EVENT, onOpen);
    return () => window.removeEventListener(OPEN_EVENT, onOpen);
  }, []);
  // The fps line of the last game, from its log.
  useEffect(() => {
    if (running || !ov.last_session) return;
    api.perfReport(false).then((r) => setLastFps(r.samples.map((s) => s.fps))).catch(() => setLastFps([]));
  }, [running, ov.last_session?.started]); // eslint-disable-line react-hooks/exhaustive-deps

  // On the console the big button has the focus on arrival and whenever the game closes.
  const focusPlay = () => playBtn.current?.querySelector<HTMLElement>("button")?.focus({ preventScroll: true });
  useEffect(() => { if (consoleMode) focusPlay(); }, [consoleMode]);
  useEffect(() => {
    if (consoleMode && !running && (document.activeElement === document.body || !document.activeElement)) focusPlay();
  }, [running, consoleMode]);

  // «Abriendo el juego…» is only true until the game shows its first frames, or until it closes.
  const OPENING = t("Abriendo el juego…");
  const wasRunning = useRef(false);
  const power = useRef("");
  const settle = (m: Msg) => (m?.text.startsWith(OPENING) ? (power.current ? { tone: "info" as const, text: power.current } : null) : m);
  useEffect(() => {
    if (wasRunning.current && !running) setMsg(settle);
    wasRunning.current = running;
  }, [running]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    if (live.report && live.report.summary.samples > 0) setMsg(settle);
  }, [live.report]); // eslint-disable-line react-hooks/exhaustive-deps

  async function play(profile: ProfileKey, safe = false) {
    setBusy(safe ? "safe" : profile);
    setMsg(null);
    try {
      const r = await api.play(profile, safe);
      power.current = r.power ? t(r.power) : "";
      const parts = [OPENING];
      if (safe) parts.push(isVodka ? t("Modo seguro: sin mods y sin las opciones experimentales de VODKA, solo esta partida.") : t("Sin mods, solo esta vez."));
      parts.push(t("La ventana tarda unos segundos en aparecer."));
      if (expert && r.backup) parts.push(t("Copia de partidas: {path}.", { path: r.backup }));
      if (expert && r.mods.length) parts.push(t("Mods cargados: {mods}.", { mods: r.mods.join(", ") }));
      if (r.power) parts.push(t(r.power));
      setMsg({ tone: "ok", text: parts.join(" ") });
      refresh();
    } catch (e) {
      setMsg({ tone: "error", text: t(errText(e)) });
    } finally {
      setBusy(null);
    }
  }

  async function makeSandbox(copy: boolean) {
    setBusy("mk-sandbox");
    setMsg(null);
    try {
      const r = await api.initSandbox(copy);
      setMsg({ tone: "ok", text: copy ? t("Sandbox creado con una copia de tus partidas. Tu historia no se toca.") : r ? t("Perfil sandbox listo: {r}.", { r: t(r) }) : t("Perfil sandbox listo.") });
      refresh();
    } catch (e) {
      setMsg({ tone: "error", text: t(errText(e)) });
    } finally {
      setBusy(null);
    }
  }

  async function setCfg(patch: Partial<typeof cfg>) {
    try { await api.setConfig(patch); refresh(); } catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); }
  }

  const saves = (slots ?? []).filter((s) => s.kind === "partida");
  const lastSave = saves[0];
  const active = ports?.ports.find((p) => p.active);
  const sample = live.report?.samples[live.report.samples.length - 1];
  const pace = live.report?.pacing[live.report.pacing.length - 1];
  const minutes = ov.session ? Math.max(0, Math.round((Date.now() / 1000 - ov.session.started_ts) / 60)) : 0;
  const get = (k: string) => settings?.find((o) => o.key === k)?.value ?? "default";
  const installed = (shop?.offers ?? []).filter((o) => o.installed);
  const updates = installed.filter((o) => o.update);
  const fresh = [...(shop?.offers ?? [])].filter((o) => !o.experimental).sort((a, b) => b.build.date.localeCompare(a.build.date)).slice(0, 4);
  const last = ov.last_session;
  const portLabel = active?.name ?? (isVodka ? "VODKA" : ov.version ? `LarpCity ${ov.version}` : t("para LarpCity"));
  const anyBusy = busy !== null;

  return (
    <div className="page">
      <section className="sky hero" aria-labelledby="hero-h">
        <Sky />
        <div className="hero__eyebrow">
          <span className="pill pill--glass">{portLabel}</span>
          <span className="pill pill--glass">{t(PROFILE_LABEL[ov.session?.profile ?? "main"])}</span>
          <span className="pill pill--glass">{GREETING[sky.phase]}</span>
        </div>
        <h1 id="hero-h" tabIndex={-1}>{running ? t("Estás jugando") : lastSave ? t("Sigue donde lo dejaste") : t("Empieza tu partida")}</h1>
        <p className="hero__line">
          {running
            ? t("{profile}, {min} min. Cuando salgas del juego vuelves aquí.", { profile: t(PROFILE_LABEL[ov.session?.profile ?? "main"]), min: minutes })
            : lastSave ? <>{t("Último guardado:")} <strong>{lastSave.name || lastSave.id}</strong>, {fmtStamp(lastSave.modified)}.</>
            : slots ? t("Aún no hay partidas guardadas: empezarás desde el principio.") : " "}
        </p>
        <div className="hero__actions" ref={playBtn}>
          <Button kind="primary" xl icon="jugar" onClick={() => play("main")} busy={busy === "main"} disabled={running || anyBusy}>
            {busy === "main" ? t("arrancando…") : t("jugar")}
          </Button>
          <Button icon="opciones" onClick={() => setLaunchOpen((o) => !o)} expanded={launchOpen} controls="launch-opts">{t("opciones de lanzamiento")}</Button>
        </div>
        {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}
        {running ? (
          <dl className="hero__stat hero__stat--live">
            <dt>{t("ahora")}</dt>
            <dd>{sample ? t("{fps} fps", { fps: fmt1(sample.fps) }) : t("esperando")}</dd>
            <Sparkline values={live.fps} />
            <dt>{sample?.gpu_busy != null ? t("gráfica al {pct} %", { pct: fmtInt(sample.gpu_busy) }) : t("leyendo el registro del juego")}</dt>
          </dl>
        ) : last && last.avg_fps > 0 ? (
          <dl className="hero__stat">
            <dt>{t("tu última partida")}</dt>
            <dd>{t("{fps} fps", { fps: fmt1(last.avg_fps) })}</dd>
            <Sparkline values={lastFps} />
            <dt>{last.crash ? t("{min} min, se cerró sola", { min: fmtInt(last.minutes) }) : t("{min} min, sin cierres", { min: fmtInt(last.minutes) })}</dt>
          </dl>
        ) : null}
      </section>

      <section className="launch" id="launch-opts" hidden={!launchOpen} aria-labelledby="launch-h">
          <div className="launch__body">
            <h2 id="launch-h">{t("opciones de lanzamiento")}</h2>
            <div className="launch__grid">
              <div className="launch__col">
                <span className="field__label" id="console-label">{t("consola que ve el juego")}</span>
                <Segmented name="consola" labelledBy="console-label" value={cfg.console} disabled={running}
                  onChange={(v) => setCfg({ console: v as "x" | "s" })} options={[{ value: "x", label: "Series X" }, { value: "s", label: "Series S" }]} />
                <p className="field__hint">{t("LarpCity recomienda Series S con 6 a 12 GB de VRAM.")}</p>
                <span className="field__label" id="input-label">{t("cómo juegas")}</span>
                <Segmented name="control" labelledBy="input-label" value={cfg.input} disabled={running}
                  onChange={(v) => {
                    const input = v as "auto" | "mnk" | "pad";
                    // Icons follow the device unless one was picked by hand.
                    const prompts = input === "mnk" && cfg.prompts === "auto" ? "keys" : input === "pad" && cfg.prompts === "keys" ? "auto" : cfg.prompts;
                    setCfg({ input, prompts });
                  }}
                  options={[{ value: "auto", label: t("los dos") }, { value: "mnk", label: t("teclado y ratón") }, { value: "pad", label: t("mando") }]} />
                <p className="field__hint">{INPUT_HINT[cfg.input]}</p>
                <Field label={t("Iconos de botones")} htmlFor="t-prompts">
                  <Select id="t-prompts" value={cfg.prompts} disabled={running} options={["auto", "keys", "xbox", "playstation"]}
                    labels={(v) => PROMPT_LABEL[v] ?? v} onChange={(v) => setCfg({ prompts: v as "auto" | "xbox" | "playstation" | "keys" })} />
                </Field>
              </div>
              <div className="launch__col">
                <Toggle id="t-backup" label={t("copia de partidas antes de jugar")} checked={cfg.backup_before_launch} onChange={(v) => setCfg({ backup_before_launch: v })} />
                <Toggle id="t-hdr" label={t("salida HDR10")} checked={cfg.hdr} onChange={(v) => setCfg({ hdr: v })} disabled={running} />
                <Toggle id="t-intro" label={t("ver el vídeo de inicio")} checked={cfg.intro} onChange={(v) => setCfg({ intro: v })} disabled={running} />
                {!ov.sandbox_ready ? (
                  <div className="stack">
                    <p className="field__hint">{t("El sandbox es un perfil aparte, con sus propias partidas, ajustes y mods. Comparte la caché de shaders, así que no recompila nada.")}</p>
                    <div className="row"><Button kind="quiet" onClick={() => makeSandbox(false)} busy={busy === "mk-sandbox"} disabled={running || anyBusy}>{t("crear sandbox vacío")}</Button></div>
                  </div>
                ) : null}
              </div>
            </div>
            {!running ? (
              <dl className="readouts" aria-label={t("Qué se va a lanzar")}>
                <Readout label={t("escalado")} value={settings ? (get("upscaler") === "default" ? t("el que elige el juego") : `${t(valueLabel(get("upscaler")))}, ${get("upscaler_mode") === "default" ? t("modo del juego") : t(valueLabel(get("upscaler_mode")))}`) : "…"} />
                <Readout label="frame generation" value={settings ? t("{mode} con {gen}", { mode: t(valueLabel(get("frame_generation"))), gen: t(valueLabel(get("frame_generator"))) }) : "…"} />
                <Readout label={t("límite de fps")} value={opts ? `${opts.frame_rate} fps` : "…"} />
                <Readout label={t("pipelines compilados (log)")} value={pipelines === null ? t("contando…") : fmtInt(pipelines)} />
                <Readout label={t("última sesión")} value={last ? t("{started}, {min} min, {fps} fps del juego", { started: last.started, min: fmt1(last.minutes), fps: fmt1(last.avg_fps) }) : t("sin registrar todavía")} />
                <Readout label={t("gráficos")} value={<a href="#ajustes/graficos">{t("cambiar en ajustes")}</a>} />
              </dl>
            ) : null}
          </div>
        </section>

      {pre?.vodka && pre.findings.length ? (
        <section className="group" aria-labelledby="pre-h">
          <h2 id="pre-h">{pre.ok ? t("antes de jugar, revisa esto") : t("así VODKA no va a arrancar")}</h2>
          <ul className="checks">
            {pre.findings.map((f, i) => (
              <li key={f.code + i} className={`check check--${f.level === "block" ? "fail" : f.level}`}>
                <span className="check__status">{f.level === "block" ? t("fallo") : f.level === "warn" ? t("revisar") : t("info")}</span>
                <div className="check__body"><p>{t(f.text)}</p></div>
                <span />
              </li>
            ))}
          </ul>
        </section>
      ) : null}

      <CrashCard last={ov.last_session} running={running} isVodka={isVodka} busy={busy === "safe"} disabled={anyBusy} onSafe={() => play(ov.last_session?.profile === "sandbox" ? "sandbox" : "main", true)} />

      {!running ? <PowerBanner /> : null}
      {!running ? <AutotuneCard /> : null}

      {running ? (
        <section className="stack" aria-labelledby="live-h">
          <h2 id="live-h">{t("cómo va")}</h2>
          <dl className="readouts">
            <Readout label={t("fps del juego")} value={sample ? fmt1(sample.fps) : t("esperando")} live />
            <Readout label={t("uso de la gráfica")} value={sample?.gpu_busy != null ? `${fmtInt(sample.gpu_busy)} %` : t("esperando")} />
            <Readout label={t("memoria de la gráfica")} value={sample?.vram_used ? t("{used} de {total} GB", { used: fmt1(sample.vram_used / 1024), total: fmt1((sample.vram_budget ?? 0) / 1024) }) : t("esperando")} />
            {expert ? <Readout label={t("presentaciones por segundo")} value={pace && pace.median > 0 ? fmt1(1000 / pace.median) : t("esperando")} live /> : null}
            {expert ? <Readout label={t("en juego")} value={`${minutes} min`} /> : null}
            {expert ? <Readout label={t("perfil")} value={t(PROFILE_LABEL[ov.session?.profile ?? "main"])} /> : null}
          </dl>
          <Notice tone="info">{t("El juego está abierto. Los ajustes gráficos se cambian ahora desde el menú F10 dentro del juego.")}</Notice>
        </section>
      ) : null}

      <section aria-labelledby="ways-h">
        <div className="section-head"><h2 id="ways-h">{t("otras formas de jugar")}</h2></div>
        <div className="ways">
          {ov.sandbox_ready ? (
            <WayCard icon="sandbox" tone="violet" title={t("sandbox")} line={t("Una copia aparte para hacer el loco con mods.")}
              onClick={() => play("sandbox")} busy={busy === "sandbox"} disabled={running || anyBusy} />
          ) : (
            <WayCard icon="sandbox" tone="violet" title={t("crear mi sandbox")}
              line={running ? t("Cierra el juego para crearlo.") : ov.sandbox_elsewhere.length ? t("Cada port tiene el suyo: el de {otros} va aparte y este {port} aún no tiene.", { otros: ov.sandbox_elsewhere.join(t(" y ")), port: ov.port_name }) : t("Una copia aparte de tus partidas para hacer el loco con mods sin miedo a romper tu historia.")}
              onClick={() => makeSandbox(true)} busy={busy === "mk-sandbox"} disabled={running || anyBusy} />
          )}
          <WayCard icon="sinmods" tone="sea" title={t("sin mods")} line={isVodka ? t("Solo esta vez, sin mods ni las opciones experimentales de VODKA.") : t("Solo esta vez, sin desinstalar nada.")}
            onClick={() => play("main", true)} busy={busy === "safe"} disabled={running || anyBusy} />
          <WayCard icon="online" title="online" line={t("Servidores de la comunidad con VI:MP o AmericasM.")} href="#online" />
        </div>
      </section>

      <div className="grid-3">
        <Card title={t("tu port")} icon="ports"
          pill={active ? (active.ok && active.game_ok ? <span className="pill pill--ok">{t("listo")}</span> : <span className="pill pill--bad">{t("revisar")}</span>) : null}
          foot={<a className="btn btn--secondary" href="#ports"><span>{t("cambiar de port")}</span></a>}>
          <p className="card__line"><strong>{portLabel}</strong>{active?.installed ? `, ${active.installed}` : ""}</p>
          <dl className="readouts">
            <Readout label={t("mods")} value={shop ? String(installed.length) : "…"} />
            <Readout label={t("caché")} value={active ? (active.has_cache ? t("hecha") : t("por hacer")) : "…"} />
            <Readout label={t("consola")} value={`Series ${cfg.console.toUpperCase()}`} />
          </dl>
        </Card>

        <Card title={t("tus partidas")} icon="partidas"
          foot={<>
            <a className="btn btn--secondary" href="#partidas/traer"><Icon name="traer" size="sm" /><span>{t("traer de la consola")}</span></a>
            <a className="btn btn--quiet" href="#partidas/subir"><Icon name="subir" size="sm" /><span>{t("subir a Xbox")}</span></a>
          </>}>
          {saves.length ? (
            <ul className="list">
              {saves.slice(0, 3).map((s) => <li key={s.id}><strong>{s.name || s.id}</strong><span className="muted">{fmtStamp(s.modified)}</span></li>)}
            </ul>
          ) : <p className="card__line">{slots ? t("Aún no hay partidas en historia. Guarda una en el juego o tráela de la consola.") : "…"}</p>}
        </Card>

        <Card title={t("tus mods")} icon="tienda"
          pill={updates.length ? <span className="pill pill--sun">{updates.length === 1 ? t("1 versión nueva") : t("{n} versiones nuevas", { n: updates.length })}</span> : null}
          foot={<>
            {updates.length ? <a className="btn btn--secondary" href="#tienda/instalados"><span>{t("ver las actualizaciones")}</span></a> : null}
            <a className="btn btn--quiet" href={installed.length ? "#tienda/instalados" : "#tienda"}><span>{t("ir a la tienda")}</span></a>
          </>}>
          {installed.length ? (
            <ul className="list">
              {[...updates, ...installed.filter((o) => !o.update)].slice(0, 3).map((o) => (
                <li key={o.id}><strong>{o.name}</strong><span className="muted">{o.update ? `${o.installed} → ${o.build.version}` : t("al día")}</span></li>
              ))}
            </ul>
          ) : <p className="card__line">{shop ? t("Aún no tienes mods de la tienda en {who}.", { who: shop.port_name || portLabel }) : "…"}</p>}
        </Card>
      </div>

      {fresh.length ? (
        <section aria-labelledby="new-h">
          <div className="section-head"><h2 id="new-h">{t("novedades en la tienda")}</h2><a href="#tienda">{t("ver todo")}</a></div>
          <div className="mods">
            {fresh.map((o) => (
              <a key={o.id} className="mod" href={`#tienda?mod=${encodeURIComponent(o.id)}`}>
                <Picture className="shop-pic" page={o.page} url={o.images[0]} alt="" />
                <span className="mod__body"><strong>{o.name}</strong><span>{t("{category}, de {author}", { category: CATEGORY[o.category] ?? o.category, author: o.author })}</span></span>
              </a>
            ))}
          </div>
        </section>
      ) : null}

      {consoleMode ? (
        <p className="keys-legend">
          <span><kbd>A</kbd> {t("elegir")}</span>
          <span><kbd>B</kbd> {t("volver")}</span>
          <span><kbd>LB</kbd><kbd>RB</kbd> {t("secciones")}</span>
          <span><kbd>LT</kbd><kbd>RT</kbd> {t("pestañas")}</span>
          <span><kbd>Start</kbd> {t("apagar o salir")}</span>
        </p>
      ) : null}
    </div>
  );
}

/** Shut down, restart or leave the console account. Its own dialog, so the pad can reach it. */
export function PowerMenu({ open, onClose, consoleMode }: { open: boolean; onClose: () => void; consoleMode: boolean }) {
  const ref = useRef<HTMLDialogElement>(null);
  const [confirm, setConfirm] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const actions = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const d = ref.current;
    if (!d) return;
    if (open && !d.open) { setConfirm(null); setErr(null); d.showModal(); }
    if (!open && d.open) d.close();
  }, [open]);

  // After the dialog opens. A fresh set of buttons for each step, focus on the safe one: a double press never confirms.
  useEffect(() => {
    if (!open) return;
    const btns = actions.current?.querySelectorAll<HTMLButtonElement>("button");
    if (!btns?.length) return;
    (confirm ? btns[btns.length - 1] : btns[0]).focus();
  }, [confirm, open]);

  const LABEL: Record<string, string> = {
    shutdown: t("apagar el ordenador"),
    restart: t("reiniciar el ordenador"),
    logoff: t("volver a Windows"),
  };

  async function run(action: string) {
    setErr(null);
    try {
      await api.power(action);
    } catch (e) { setErr(errText(e)); setConfirm(null); }
  }

  return (
    <dialog ref={ref} className="power" aria-labelledby="power-title" onClose={onClose}>
      <h2 id="power-title">{confirm ? t("¿{action}?", { action: LABEL[confirm] }) : t("apagar o salir")}</h2>
      {confirm ? (
        <div className="power__actions" key="confirm" ref={actions}>
          <Button kind="primary" onClick={() => run(confirm)}>{t("sí, {action}", { action: LABEL[confirm] })}</Button>
          <Button onClick={() => setConfirm(null)}>{t("no")}</Button>
        </div>
      ) : (
        <div className="power__actions" key="choose" ref={actions}>
          <Button onClick={() => setConfirm("shutdown")}>{t("apagar")}</Button>
          <Button onClick={() => setConfirm("restart")}>{t("reiniciar")}</Button>
          {consoleMode ? <Button onClick={() => setConfirm("logoff")}>{t("volver a Windows")}</Button> : null}
          <Button kind="quiet" onClick={onClose}>{t("cancelar")}</Button>
        </div>
      )}
      {consoleMode && !confirm ? (
        <p className="field__hint">{t("Volver a Windows cierra esta sesión de consola; entras en tu cuenta de siempre con tu PIN.")}</p>
      ) : null}
      {err ? <Notice tone="error">{t(err)}</Notice> : null}
    </dialog>
  );
}
