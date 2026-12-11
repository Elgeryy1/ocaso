import { useEffect, useState } from "react";
import { api, PROFILE_LABEL, errText, fmt1, fmtInt, IniOption, LogReport, Overview, ProfileKey, Slot } from "../api";
import { valueLabel } from "../labels";
import { Button, Field, Notice, Readout, Segmented, Select, Toggle } from "../ui";
import { CrashCard } from "./CrashCard";

const INPUT_HINT: Record<string, string> = {
  auto: "Mando y teclado con ratón a la vez, como viene LarpCity.",
  mnk: "Solo teclado y ratón: el juego ignora el mando. Se aplica al arrancar.",
  pad: "Solo mando: el juego ignora teclado y ratón. Se aplica al arrancar.",
};
const PROMPT_LABEL: Record<string, string> = { auto: "según el mando conectado", keys: "teclas del teclado", xbox: "Xbox", playstation: "PlayStation" };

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

  useEffect(() => {
    api.listSlots("main").then(setSlots).catch(() => setSlots([]));
    api.getSettings("main").then(setSettings).catch(() => setSettings([]));
    api.getOptions().then(setOpts).catch(() => setOpts(null));
    api.modsState().then((m) => setMods({ main: m.library.filter((x) => x.main).length, sandbox: m.library.filter((x) => x.sandbox).length })).catch(() => setMods(null));
    api.pipelineCount().then(setPipelines).catch(() => setPipelines(null));
  }, [running]);

  useEffect(() => {
    if (!running) { setLive(null); return; }
    const poll = () => api.perfReport().then(setLive).catch(() => undefined);
    poll();
    const t = window.setInterval(poll, 3000);
    return () => window.clearInterval(t);
  }, [running]);

  const lastSave = slots?.find((s) => s.kind === "partida");
  const get = (k: string) => settings?.find((o) => o.key === k)?.value ?? "default";

  async function setCfg(patch: Partial<typeof cfg>) {
    try { await api.setConfig(patch); refresh(); } catch (e) { setMsg({ tone: "error", text: errText(e) }); }
  }

  async function play(profile: ProfileKey, safe = false) {
    setBusy(safe ? "safe" : profile);
    setMsg(null);
    try {
      const r = await api.play(profile, safe);
      const parts = [`LarpCity arrancado (proceso ${r.pid}).`];
      if (safe) parts.push("Modo seguro: sin mods, solo esta partida.");
      if (r.backup) parts.push(`Copia de partidas: ${r.backup}.`);
      if (r.mods.length) parts.push(`Mods cargados: ${r.mods.join(", ")}.`);
      if (r.power) parts.push(r.power);
      setMsg({ tone: "ok", text: parts.join(" ") });
      refresh();
    } catch (e) {
      setMsg({ tone: "error", text: errText(e) });
    } finally {
      setBusy(null);
    }
  }

  async function prepareSandbox(copy: boolean) {
    setPreparing(true);
    try {
      const r = await api.initSandbox(copy);
      setMsg({ tone: "ok", text: `Perfil sandbox listo${r ? `: ${r}` : ""}.` });
      refresh();
    } catch (e) {
      setMsg({ tone: "error", text: errText(e) });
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
        <h1 id="play-title" className="play__head">
          <span className="verb">sigue</span> donde lo dejaste.
        </h1>
        <p className="lead">
          {lastSave
            ? <>Último guardado: <strong>{lastSave.name || lastSave.id}</strong>, {lastSave.modified}.</>
            : slots ? "Aún no hay partidas guardadas en el perfil de historia." : " "}
        </p>

        <div className="play__actions">
          <Button kind="primary" onClick={() => play("main")} busy={busy === "main"} disabled={running || busy !== null}>
            {ov.sandbox_ready ? "jugar historia" : "jugar"}
          </Button>
          {ov.sandbox_ready ? (
            <Button onClick={() => play("sandbox")} busy={busy === "sandbox"} disabled={running || busy !== null}>
              jugar en sandbox
            </Button>
          ) : null}
          <Button kind="quiet" onClick={() => play("main", true)} busy={busy === "safe"} disabled={running || busy !== null} title="Una partida con todos los mods apagados, sin desinstalar nada">
            sin mods
          </Button>
        </div>
        {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}
        <CrashCard last={ov.last_session} running={running} busy={busy === "safe"} onSafe={() => play(ov.last_session?.profile === "sandbox" ? "sandbox" : "main", true)} />
        {running ? (
          <Notice tone="info">El juego está abierto. Los ajustes gráficos se cambian ahora desde el menú F10 dentro del juego.</Notice>
        ) : null}
      </section>

      <section className="ticket blueprint" aria-label="Qué se va a lanzar">
        <div className="ticket__row">
          <div className="ticket__console">
            <span className="field__label" id="console-label">consola que ve el juego</span>
            <Segmented
              name="consola"
              labelledBy="console-label"
              value={cfg.console}
              disabled={running}
              onChange={(v) => setCfg({ console: v as "x" | "s" })}
              options={[{ value: "x", label: "Series X" }, { value: "s", label: "Series S" }]}
            />
            <p className="field__hint">LarpCity recomienda Series S con 6 a 12 GB de VRAM.</p>
            <span className="field__label" id="input-label">cómo juegas</span>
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
              options={[{ value: "auto", label: "los dos" }, { value: "mnk", label: "teclado y ratón" }, { value: "pad", label: "mando" }]}
            />
            <p className="field__hint">{INPUT_HINT[cfg.input]}</p>
            <Field label="Iconos de botones" htmlFor="t-prompts">
              <Select id="t-prompts" value={cfg.prompts} disabled={running} options={["auto", "keys", "xbox", "playstation"]}
                labels={(v) => PROMPT_LABEL[v] ?? v} onChange={(v) => setCfg({ prompts: v as "auto" | "xbox" | "playstation" | "keys" })} />
            </Field>
          </div>
          <div className="ticket__toggles">
            <Toggle id="t-backup" label="copia de partidas antes de jugar" checked={cfg.backup_before_launch} onChange={(v) => setCfg({ backup_before_launch: v })} />
            <Toggle id="t-hdr" label="salida HDR10" checked={cfg.hdr} onChange={(v) => setCfg({ hdr: v })} disabled={running} />
            <Toggle id="t-intro" label="ver el vídeo de inicio" checked={cfg.intro} onChange={(v) => setCfg({ intro: v })} disabled={running} />
          </div>
        </div>

        {running ? (
          <dl className="readouts">
            <Readout label="fps del juego" value={lastSample ? fmt1(lastSample.fps) : "esperando"} live />
            <Readout label="presentaciones por segundo" value={lastPace && lastPace.median > 0 ? fmt1(1000 / lastPace.median) : "esperando"} live />
            <Readout label="uso de la gráfica" value={lastSample?.gpu_busy != null ? `${fmtInt(lastSample.gpu_busy)} %` : "esperando"} />
            <Readout label="VRAM" value={lastSample?.vram_used ? `${fmtInt(lastSample.vram_used)} de ${fmtInt(lastSample.vram_budget ?? 0)} MB` : "esperando"} />
            <Readout label="en juego" value={`${elapsed} min`} />
            <Readout label="perfil" value={PROFILE_LABEL[ov.session?.profile ?? "main"]} />
          </dl>
        ) : (
          <dl className="readouts">
            <Readout label="escalado" value={settings ? (get("upscaler") === "default" ? "el que elige el juego" : `${valueLabel(get("upscaler"))}, ${get("upscaler_mode") === "default" ? "modo del juego" : valueLabel(get("upscaler_mode"))}`) : "…"} />
            <Readout label="frame generation" value={settings ? `${valueLabel(get("frame_generation"))} con ${valueLabel(get("frame_generator"))}` : "…"} />
            <Readout label="límite de fps" value={opts ? `${opts.frame_rate} fps` : "…"} />
            <Readout label="mods activos" value={mods ? `${mods.main} en historia, ${mods.sandbox} en sandbox` : "…"} />
            <Readout label="pipelines compilados (log)" value={pipelines === null ? "contando…" : fmtInt(pipelines)} />
            <Readout label="última sesión" value={ov.last_session ? `${ov.last_session.started}, ${fmt1(ov.last_session.minutes)} min, ${fmt1(ov.last_session.avg_fps)} fps del juego` : "sin registrar todavía"} />
          </dl>
        )}
      </section>

      {!ov.sandbox_ready ? (
        <section className="sandbox-setup" aria-labelledby="sb-head">
          <h2 id="sb-head">sandbox</h2>
          <p>
            El sandbox es un perfil aparte, con sus propias partidas, ajustes y mods. Comparte la caché de shaders, así que no recompila nada.
          </p>
          <div className="row">
            <Button onClick={() => prepareSandbox(true)} busy={preparing} disabled={running}>crear sandbox con copia de mis partidas</Button>
            <Button kind="quiet" onClick={() => prepareSandbox(false)} disabled={running || preparing}>crear sandbox vacío</Button>
          </div>
        </section>
      ) : null}
    </div>
  );
}
