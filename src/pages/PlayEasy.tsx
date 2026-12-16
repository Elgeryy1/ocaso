import { useEffect, useRef, useState } from "react";
import { api, errText, fmt1, fmtStamp, IniOption, LogReport, Overview, PortsState, PROFILE_LABEL, ProfileKey, Slot } from "../api";
import { t } from "../i18n";
import { PRESETS } from "../labels";
import { Button, Notice, Readout } from "../ui";
import { CrashCard } from "./CrashCard";

// Jugar, the easy way: one big button, the three ways to play as cards, and a line saying how the
// game is set up with a link to change it. The full launch ticket lives in expert mode.

function presetName(settings: IniOption[] | null): string | null {
  if (!settings) return null;
  const v = (k: string) => settings.find((o) => o.key === k)?.value;
  const p = PRESETS.find((x) => ["upscaler_mode", "texture_detail"].every((k) => v(k) === x.values[k]));
  return p ? t(p.name) : t("a tu manera");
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
  const OPENING = t("Abriendo el juego…");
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
    // Paused while Ocaso is hidden (minimised, behind the game): nobody is looking.
    const poll = () => { if (!document.hidden) api.perfReport(true).then(setLive).catch(() => undefined); };
    poll();
    const timer = window.setInterval(poll, 3000);
    document.addEventListener("visibilitychange", poll);
    return () => { window.clearInterval(timer); document.removeEventListener("visibilitychange", poll); };
  }, [running]);

  const play = async (profile: ProfileKey, safe = false) => {
    setBusy(safe ? "safe" : profile);
    setMsg(null);
    try {
      const r = await api.play(profile, safe);
      power.current = r.power ?? "";
      setMsg({ tone: "ok", text: `${OPENING}${safe ? ` ${t("Sin mods, solo esta vez.")}` : ""} ${t("La ventana tarda unos segundos en aparecer.")}${r.power ? ` ${t(r.power)}` : ""}` });
      refresh();
    } catch (e) {
      setMsg({ tone: "error", text: t(errText(e)) });
    } finally {
      setBusy(null);
    }
  };

  const makeSandbox = async () => {
    setBusy("mk-sandbox");
    setMsg(null);
    try {
      await api.initSandbox(true);
      setMsg({ tone: "ok", text: t("Sandbox creado con una copia de tus partidas. Tu historia no se toca.") });
      refresh();
    } catch (e) {
      setMsg({ tone: "error", text: t(errText(e)) });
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
        <h1 id="play-title" tabIndex={-1}>{running ? t("Estás jugando") : lastSave ? t("Sigue donde lo dejaste") : t("Empieza tu partida")}</h1>
        <p className="lead">
          {running
            ? `${t(PROFILE_LABEL[ov.session?.profile ?? "main"])}, ${minutes} min.`
            : lastSave ? <>{t("Último guardado:")} <strong>{lastSave.name || lastSave.id}</strong>, {fmtStamp(lastSave.modified)}.</> : t("Aún no hay partidas guardadas: empezarás desde el principio.")}
        </p>
        <div className="hero__actions">
          <Button kind="primary" big onClick={() => play("main")} busy={busy === "main"} disabled={running || busy !== null}>{t("jugar")}</Button>
        </div>
        {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}
      </section>

      <CrashCard last={ov.last_session} running={running} busy={busy === "safe"} disabled={busy !== null} onSafe={() => play(ov.last_session?.profile === "sandbox" ? "sandbox" : "main", true)} />

      {running ? (
        <dl className="readouts" aria-label={t("Cómo va")}>
          <Readout label={t("fps del juego")} value={sample ? fmt1(sample.fps) : t("esperando")} live />
          <Readout label={t("uso de la gráfica")} value={sample?.gpu_busy != null ? `${Math.round(sample.gpu_busy)} %` : t("esperando")} />
          <Readout label={t("memoria de la gráfica")} value={sample?.vram_used ? t("{used} de {total} GB", { used: fmt1(sample.vram_used / 1024), total: fmt1((sample.vram_budget ?? 0) / 1024) }) : t("esperando")} />
        </dl>
      ) : null}

      <section aria-labelledby="ways-h" className="stack">
        <h2 id="ways-h">{t("otras formas de jugar")}</h2>
        <div className="cards">
          <div className="card">
            <span className="card__title">{t("Sandbox")}</span>
            <span className="card__line">{t("Una copia aparte de tus partidas para hacer el loco con mods sin miedo a romper tu historia.")}</span>
            {!ov.sandbox_ready && ov.sandbox_elsewhere.length ? <span className="card__line">{t("Cada port tiene el suyo: el de {otros} va aparte y este {port} aún no tiene.", { otros: ov.sandbox_elsewhere.join(t(" y ")), port: ov.port_name })}</span> : null}
            {!ov.sandbox_ready && running ? <span className="card__line">{t("Cierra el juego para crearlo.")}</span> : null}
            <div className="card__actions">
              {ov.sandbox_ready
                ? <Button onClick={() => play("sandbox")} busy={busy === "sandbox"} disabled={running || busy !== null}>{t("jugar en sandbox")}</Button>
                : <Button onClick={makeSandbox} busy={busy === "mk-sandbox"} disabled={running || busy !== null}>{t("crear mi sandbox")}</Button>}
            </div>
          </div>
          <div className="card">
            <span className="card__title">{t("Sin mods")}</span>
            <span className="card__line">{t("Una partida con todos los mods apagados, sin desinstalar nada. Si el juego falla, así sabes si es por un mod.")}</span>
            <div className="card__actions">
              <Button onClick={() => play("main", true)} busy={busy === "safe"} disabled={running || busy !== null}>{t("jugar sin mods")}</Button>
            </div>
          </div>
          <a className="card" href="#online">
            <span className="card__title">{t("Online con más gente")}</span>
            <span className="card__line">{t("Servidores de la comunidad con VI:MP o AmericasM. Ocaso los instala y los deja listos con tu port.")}</span>
            <span className="card__meta">{t("ir a online")}</span>
          </a>
        </div>
      </section>

      <section className="group" aria-labelledby="setup-h">
        <div className="group__head">
          <h2 id="setup-h">{t("cómo está puesto")}</h2>
          <div className="row"><a className="btn btn--quiet" href="#ayuda"><span>{t("me va lento o se ve mal")}</span></a></div>
        </div>
        <dl className="readouts">
          <Readout label={t("consola")} value={`Xbox Series ${ov.config.console.toUpperCase()}`} />
          <Readout label={t("gráficos")} value={presetName(settings) ?? (ov.main_settings ? "…" : t("se crean al jugar"))} />
          <Readout label="port" value={active ? `${active.name}` : ov.version ? `LarpCity ${ov.version}` : "…"} />
        </dl>
      </section>
    </div>
  );
}
