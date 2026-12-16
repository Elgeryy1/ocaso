import { useEffect, useState } from "react";
import { api, PROFILE_LABEL, errText, fmt1, fmtInt, IniOption, LogReport, Overview, ProfileKey, Slot } from "../api";
import { t } from "../i18n";
import { valueLabel } from "../labels";
import { Button, Field, Notice, Readout, Segmented, Select, Toggle } from "../ui";
import { CrashCard } from "./CrashCard";
import { VodkaPreflight, vodkaUpdateApi } from "../api-vodka-update";

const INPUT_HINT: Record<string, string> = {
  auto: t("Mando y teclado con ratón a la vez, como viene LarpCity."),
  mnk: t("Solo teclado y ratón: el juego ignora el mando. Se aplica al arrancar."),
  pad: t("Solo mando: el juego ignora teclado y ratón. Se aplica al arrancar."),
};
const PROMPT_LABEL: Record<string, string> = { auto: t("según el mando conectado"), keys: t("teclas del teclado"), xbox: "Xbox", playstation: "PlayStation" };

export function Play({ ov, refresh }: { ov: Overview; refresh: () => void }) {
  const cfg = ov.config;
  const running = !!ov.running_pid;
  const [slots, setSlots] = useState<Slot[] | null>(null);
  const [settings, setSettings] = useState<IniOption[] | null>(null);
  const [opts, setOpts] = useState<{ frame_rate: string; stream_budget: string } | null>(null);
  const [mods, setMods] = useState<{ main: number; sandbox: number } | null>(null);
  const [pipelines, setPipelines] = useState<number | null>(null);
  const [live, setLive] = useState<LogReport | null>(null);
  const [busy, setBusy] = useState<ProfileKey | "safe" | null>(null);
  const [msg, setMsg] = useState<{ tone: "ok" | "error" | "info"; text: string } | null>(null);
  const [preparing, setPreparing] = useState(false);
  const isVodka = ov.port_name === "VODKA";
  // VODKA's check before playing (vodka_preflight, vodka_update.rs): shown only when it finds something.
  const [pre, setPre] = useState<VodkaPreflight | null>(null);

  useEffect(() => {
    api.listSlots("main").then(setSlots).catch(() => setSlots([]));
    api.getSettings("main").then(setSettings).catch(() => setSettings([]));
    api.getOptions().then(setOpts).catch(() => setOpts(null));
    api.modsState().then((m) => setMods({ main: m.library.filter((x) => x.main).length, sandbox: m.library.filter((x) => x.sandbox).length })).catch(() => setMods(null));
    api.pipelineCount().then(setPipelines).catch(() => setPipelines(null));
    if (isVodka && !running) vodkaUpdateApi.preflight("main").then(setPre).catch(() => setPre(null));
    else setPre(null);
  }, [running, isVodka]);

  useEffect(() => {
    if (!running) { setLive(null); return; }
    // Paused while Ocaso is hidden (minimised, behind the game): nobody is looking.
    const poll = () => { if (!document.hidden) api.perfReport(true).then(setLive).catch(() => undefined); };
    poll();
    const timer = window.setInterval(poll, 3000);
    document.addEventListener("visibilitychange", poll);
    return () => { window.clearInterval(timer); document.removeEventListener("visibilitychange", poll); };
  }, [running]);

  const lastSave = slots?.find((s) => s.kind === "partida");
  const get = (k: string) => settings?.find((o) => o.key === k)?.value ?? "default";

  async function setCfg(patch: Partial<typeof cfg>) {
    try { await api.setConfig(patch); refresh(); } catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); }
  }

  async function play(profile: ProfileKey, safe = false) {
    setBusy(safe ? "safe" : profile);
    setMsg(null);
    try {
      const r = await api.play(profile, safe);
      const parts = [t("{port} arrancado (proceso {pid}).", { port: ov.port_name || "LarpCity", pid: r.pid })];
      if (safe) parts.push(isVodka ? t("Modo seguro: sin mods y sin las opciones experimentales de VODKA, solo esta partida.") : t("Modo seguro: sin mods, solo esta partida."));
      if (r.backup) parts.push(t("Copia de partidas: {path}.", { path: r.backup }));
      if (r.mods.length) parts.push(t("Mods cargados: {mods}.", { mods: r.mods.join(", ") }));
      if (r.power) parts.push(t(r.power));
      setMsg({ tone: "ok", text: parts.join(" ") });
      refresh();
    } catch (e) {
      setMsg({ tone: "error", text: t(errText(e)) });
    } finally {
      setBusy(null);
    }
  }

  async function prepareSandbox(copy: boolean) {
    setPreparing(true);
    try {
      const r = await api.initSandbox(copy);
      setMsg({ tone: "ok", text: r ? t("Perfil sandbox listo: {r}.", { r: t(r) }) : t("Perfil sandbox listo.") });
      refresh();
    } catch (e) {
      setMsg({ tone: "error", text: t(errText(e)) });
    } finally {
      setPreparing(false);
    }
  }

  const lastSample = live?.samples[live.samples.length - 1];
  const lastPace = live?.pacing[live.pacing.length - 1];
  const elapsed = ov.session ? Math.max(0, Math.round((Date.now() / 1000 - ov.session.started_ts) / 60)) : 0;

  return (
    <div className="play">
      <section className="play__hero" aria-labelledby="play-title">
        <h1 id="play-title" className="play__head" tabIndex={-1}>
          <span className="verb">{t("sigue")}</span> {t("donde lo dejaste.")}
        </h1>
        <p className="lead">
          {lastSave
            ? <>{t("Último guardado:")} <strong>{lastSave.name || lastSave.id}</strong>, {lastSave.modified}.</>
            : slots ? t("Aún no hay partidas guardadas en el perfil de historia.") : " "}
        </p>

        <div className="play__actions">
          <Button kind="primary" onClick={() => play("main")} busy={busy === "main"} disabled={running || busy !== null}>
            {ov.sandbox_ready ? t("jugar historia") : t("jugar")}
          </Button>
          {ov.sandbox_ready ? (
            <Button onClick={() => play("sandbox")} busy={busy === "sandbox"} disabled={running || busy !== null}>
              {t("jugar en sandbox")}
            </Button>
          ) : null}
          <Button kind="quiet" onClick={() => play("main", true)} busy={busy === "safe"} disabled={running || busy !== null} title={isVodka ? t("Una partida sin mods y con Frame Warp, Neural Rendering y el arreglo de lluvia apagados; después todo vuelve como estaba") : t("Una partida con todos los mods apagados, sin desinstalar nada")}>
            {t("sin mods")}
          </Button>
        </div>
        {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}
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
        <CrashCard last={ov.last_session} running={running} isVodka={isVodka} busy={busy === "safe"} disabled={busy !== null} onSafe={() => play(ov.last_session?.profile === "sandbox" ? "sandbox" : "main", true)} />
        {running ? (
          <Notice tone="info">{t("El juego está abierto. Los ajustes gráficos se cambian ahora desde el menú F10 dentro del juego.")}</Notice>
        ) : null}
      </section>

      <section className="ticket blueprint" aria-label={t("Qué se va a lanzar")}>
        <div className="ticket__row">
          <div className="ticket__console">
            <span className="field__label" id="console-label">{t("consola que ve el juego")}</span>
            <Segmented
              name="consola"
              labelledBy="console-label"
              value={cfg.console}
              disabled={running}
              onChange={(v) => setCfg({ console: v as "x" | "s" })}
              options={[{ value: "x", label: "Series X" }, { value: "s", label: "Series S" }]}
            />
            <p className="field__hint">{t("LarpCity recomienda Series S con 6 a 12 GB de VRAM.")}</p>
            <span className="field__label" id="input-label">{t("cómo juegas")}</span>
            <Segmented
              name="control"
              labelledBy="input-label"
              value={cfg.input}
              disabled={running}
              onChange={(v) => {
                const input = v as "auto" | "mnk" | "pad";
                // Icons follow the device unless one was picked by hand.
                const prompts = input === "mnk" && cfg.prompts === "auto" ? "keys" : input === "pad" && cfg.prompts === "keys" ? "auto" : cfg.prompts;
                setCfg({ input, prompts });
              }}
              options={[{ value: "auto", label: t("los dos") }, { value: "mnk", label: t("teclado y ratón") }, { value: "pad", label: t("mando") }]}
            />
            <p className="field__hint">{INPUT_HINT[cfg.input]}</p>
            <Field label={t("Iconos de botones")} htmlFor="t-prompts">
              <Select id="t-prompts" value={cfg.prompts} disabled={running} options={["auto", "keys", "xbox", "playstation"]}
                labels={(v) => PROMPT_LABEL[v] ?? v} onChange={(v) => setCfg({ prompts: v as "auto" | "xbox" | "playstation" | "keys" })} />
            </Field>
          </div>
          <div className="ticket__toggles">
            <Toggle id="t-backup" label={t("copia de partidas antes de jugar")} checked={cfg.backup_before_launch} onChange={(v) => setCfg({ backup_before_launch: v })} />
            <Toggle id="t-hdr" label={t("salida HDR10")} checked={cfg.hdr} onChange={(v) => setCfg({ hdr: v })} disabled={running} />
            <Toggle id="t-intro" label={t("ver el vídeo de inicio")} checked={cfg.intro} onChange={(v) => setCfg({ intro: v })} disabled={running} />
          </div>
        </div>

        {running ? (
          <dl className="readouts">
            <Readout label={t("fps del juego")} value={lastSample ? fmt1(lastSample.fps) : t("esperando")} live />
            <Readout label={t("presentaciones por segundo")} value={lastPace && lastPace.median > 0 ? fmt1(1000 / lastPace.median) : t("esperando")} live />
            <Readout label={t("uso de la gráfica")} value={lastSample?.gpu_busy != null ? `${fmtInt(lastSample.gpu_busy)} %` : t("esperando")} />
            <Readout label="VRAM" value={lastSample?.vram_used ? t("{used} de {total} MB", { used: fmtInt(lastSample.vram_used), total: fmtInt(lastSample.vram_budget ?? 0) }) : t("esperando")} />
            <Readout label={t("en juego")} value={`${elapsed} min`} />
            <Readout label={t("perfil")} value={t(PROFILE_LABEL[ov.session?.profile ?? "main"])} />
          </dl>
        ) : (
          <dl className="readouts">
            <Readout label={t("escalado")} value={settings ? (get("upscaler") === "default" ? t("el que elige el juego") : `${t(valueLabel(get("upscaler")))}, ${get("upscaler_mode") === "default" ? t("modo del juego") : t(valueLabel(get("upscaler_mode")))}`) : "…"} />
            <Readout label="frame generation" value={settings ? t("{mode} con {gen}", { mode: t(valueLabel(get("frame_generation"))), gen: t(valueLabel(get("frame_generator"))) }) : "…"} />
            <Readout label={t("límite de fps")} value={opts ? `${opts.frame_rate} fps` : "…"} />
            <Readout label={t("mods activos")} value={mods ? t("{main} en historia, {sandbox} en sandbox", { main: mods.main, sandbox: mods.sandbox }) : "…"} />
            <Readout label={t("pipelines compilados (log)")} value={pipelines === null ? t("contando…") : fmtInt(pipelines)} />
            <Readout label={t("última sesión")} value={ov.last_session ? t("{started}, {min} min, {fps} fps del juego", { started: ov.last_session.started, min: fmt1(ov.last_session.minutes), fps: fmt1(ov.last_session.avg_fps) }) : t("sin registrar todavía")} />
          </dl>
        )}
      </section>

      {!ov.sandbox_ready ? (
        <section className="sandbox-setup" aria-labelledby="sb-head">
          <h2 id="sb-head">{t("sandbox")}</h2>
          <p>
            {t("El sandbox es un perfil aparte, con sus propias partidas, ajustes y mods. Comparte la caché de shaders, así que no recompila nada.")}
          </p>
          {ov.sandbox_elsewhere.length ? <p>{t("Cada port tiene el suyo: el de {otros} va aparte y este {port} aún no tiene.", { otros: ov.sandbox_elsewhere.join(t(" y ")), port: ov.port_name })}</p> : null}
          {running ? <p className="field__hint">{t("Cierra el juego para crearlo.")}</p> : null}
          <div className="row">
            <Button onClick={() => prepareSandbox(true)} busy={preparing} disabled={running}>{t("crear sandbox con copia de mis partidas")}</Button>
            <Button kind="quiet" onClick={() => prepareSandbox(false)} disabled={running || preparing}>{t("crear sandbox vacío")}</Button>
          </div>
        </section>
      ) : null}
    </div>
  );
}
