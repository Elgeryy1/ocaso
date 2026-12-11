import { useEffect, useRef, useState } from "react";
import { api, errText, fmt1, fmtStamp, IniOption, LogReport, Overview, PortsState, PROFILE_LABEL, ProfileKey, Slot } from "../api";
import { PRESETS } from "../labels";
import { Button, Notice, Readout } from "../ui";
import { CrashCard } from "./CrashCard";

// Jugar, the easy way: one big button, the three ways to play as cards, and a line saying how the
// game is set up with a link to change it. The full launch ticket lives in expert mode.

function presetName(settings: IniOption[] | null): string | null {
  if (!settings) return null;
  const v = (k: string) => settings.find((o) => o.key === k)?.value;
  const p = PRESETS.find((x) => ["upscaler_mode", "texture_detail"].every((k) => v(k) === x.values[k]));
  return p ? p.name : "a tu manera";
}

export function PlayEasy({ ov, refresh }: { ov: Overview; refresh: () => void }) {
  const running = !!ov.running_pid;
  const [slots, setSlots] = useState<Slot[] | null>(null);
  const [settings, setSettings] = useState<IniOption[] | null>(null);
  const [ports, setPorts] = useState<PortsState | null>(null);
  const [live, setLive] = useState<LogReport | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [msg, setMsg] = useState<{ tone: "ok" | "error" | "info"; text: string } | null>(null);

  useEffect(() => {
    api.listSlots("main").then(setSlots).catch(() => setSlots([]));
    api.getSettings("main").then(setSettings).catch(() => setSettings(null));
    api.portsList().then(setPorts).catch(() => setPorts(null));
  }, [running]);

  // «Abriendo el juego…» is only true until the game shows its first frames, or until it closes.
  const OPENING = "Abriendo el juego…";
  const wasRunning = useRef(false);
  const power = useRef("");
  const settle = (m: { tone: "ok" | "error" | "info"; text: string } | null) => (m?.text.startsWith(OPENING) ? (power.current ? { tone: "info" as const, text: power.current } : null) : m);
  useEffect(() => {
    if (wasRunning.current && !running) setMsg(settle);
    wasRunning.current = running;
  }, [running]);
  useEffect(() => {
    if (live && live.summary.samples > 0) setMsg(settle);
  }, [live]);

  useEffect(() => {
    if (!running) { setLive(null); return; }
    const poll = () => api.perfReport().then(setLive).catch(() => undefined);
    poll();
    const t = window.setInterval(poll, 3000);
    return () => window.clearInterval(t);
  }, [running]);

  const play = async (profile: ProfileKey, safe = false) => {
    setBusy(safe ? "safe" : profile);
    setMsg(null);
    try {
      const r = await api.play(profile, safe);
      power.current = r.power ?? "";
      setMsg({ tone: "ok", text: `${OPENING}${safe ? " Sin mods, solo esta vez." : ""} La ventana tarda unos segundos en aparecer.${r.power ? ` ${r.power}` : ""}` });
      refresh();
    } catch (e) {
      setMsg({ tone: "error", text: errText(e) });
    } finally {
      setBusy(null);
    }
  };

  const makeSandbox = async () => {
    setBusy("mk-sandbox");
    setMsg(null);
    try {
      await api.initSandbox(true);
      setMsg({ tone: "ok", text: "Sandbox creado con una copia de tus partidas. Tu historia no se toca." });
      refresh();
    } catch (e) {
      setMsg({ tone: "error", text: errText(e) });
    } finally {
      setBusy(null);
    }
  };

  const lastSave = slots?.find((s) => s.kind === "partida");
  const active = ports?.ports.find((p) => p.active);
  const sample = live?.samples[live.samples.length - 1];
  const minutes = ov.session ? Math.max(0, Math.round((Date.now() / 1000 - ov.session.started_ts) / 60)) : 0;

  return (
    <div className="page">
      <section className="hero" aria-labelledby="play-title">
        <div className="hero__sun" aria-hidden="true" />
        <h1 id="play-title" tabIndex={-1}>{running ? "Estás jugando" : lastSave ? "Sigue donde lo dejaste" : "Empieza tu partida"}</h1>
        <p className="lead">
          {running
            ? `${PROFILE_LABEL[ov.session?.profile ?? "main"]}, ${minutes} min.`
            : lastSave ? <>Último guardado: <strong>{lastSave.name || lastSave.id}</strong>, {fmtStamp(lastSave.modified)}.</> : "Aún no hay partidas guardadas: empezarás desde el principio."}
        </p>
        <div className="hero__actions">
          <Button kind="primary" big onClick={() => play("main")} busy={busy === "main"} disabled={running || busy !== null}>jugar</Button>
        </div>
        {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}
      </section>

      <CrashCard last={ov.last_session} running={running} busy={busy === "safe"} onSafe={() => play(ov.last_session?.profile === "sandbox" ? "sandbox" : "main", true)} />

      {running ? (
        <dl className="readouts" aria-label="Cómo va">
          <Readout label="fps del juego" value={sample ? fmt1(sample.fps) : "esperando"} live />
          <Readout label="uso de la gráfica" value={sample?.gpu_busy != null ? `${Math.round(sample.gpu_busy)} %` : "esperando"} />
          <Readout label="memoria de la gráfica" value={sample?.vram_used ? `${fmt1(sample.vram_used / 1024)} de ${fmt1((sample.vram_budget ?? 0) / 1024)} GB` : "esperando"} />
        </dl>
      ) : null}

      <section aria-labelledby="ways-h" className="stack">
        <h2 id="ways-h">otras formas de jugar</h2>
        <div className="cards">
          <div className="card">
            <span className="card__title">Sandbox</span>
            <span className="card__line">Una copia aparte de tus partidas para hacer el loco con mods sin miedo a romper tu historia.</span>
            <div className="card__actions">
              {ov.sandbox_ready
                ? <Button onClick={() => play("sandbox")} busy={busy === "sandbox"} disabled={running || busy !== null}>jugar en sandbox</Button>
                : <Button onClick={makeSandbox} busy={busy === "mk-sandbox"} disabled={running || busy !== null}>crear mi sandbox</Button>}
            </div>
          </div>
          <div className="card">
            <span className="card__title">Sin mods</span>
            <span className="card__line">Una partida con todos los mods apagados, sin desinstalar nada. Si el juego falla, así sabes si es por un mod.</span>
            <div className="card__actions">
              <Button onClick={() => play("main", true)} busy={busy === "safe"} disabled={running || busy !== null}>jugar sin mods</Button>
            </div>
          </div>
          <a className="card" href="#coop">
            <span className="card__title">Co-op con un amigo</span>
            <span className="card__line">Dos jugadores, cada uno en su PC. Uno monta la partida y el otro se une.</span>
            <span className="card__meta">ir a co-op</span>
          </a>
        </div>
      </section>

      <section className="group" aria-labelledby="setup-h">
        <div className="group__head">
          <h2 id="setup-h">cómo está puesto</h2>
          <div className="row"><a className="btn btn--quiet" href="#ayuda"><span>me va lento o se ve mal</span></a></div>
        </div>
        <dl className="readouts">
          <Readout label="consola" value={`Xbox Series ${ov.config.console.toUpperCase()}`} />
          <Readout label="gráficos" value={presetName(settings) ?? (ov.main_settings ? "…" : "se crean al jugar")} />
          <Readout label="port" value={active ? `${active.name}` : ov.version ? `LarpCity ${ov.version}` : "…"} />
        </dl>
      </section>
    </div>
  );
}
