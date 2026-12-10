import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";
import { api, errText, fmt1, Hardware, Overview, PortsState, UpdateInfo } from "../api";
import { recommend } from "../recommend";
import { Button, Notice } from "../ui";

// The first-run assistant: from nothing to "jugar" in five screens, each with one decision and a
// default that works. Everything it does can be changed later in Ports and Ajustes.

const STEPS = ["hola", "larpcity", "juego", "pc", "mando", "listo"] as const;
type Step = (typeof STEPS)[number];

export function Wizard({ ov, refresh, onDone }: { ov: Overview; refresh: () => void; onDone: () => void }) {
  const [step, setStep] = useState<Step>("hola");
  const i = STEPS.indexOf(step);
  const next = () => setStep(STEPS[Math.min(i + 1, STEPS.length - 1)]);
  const back = () => setStep(STEPS[Math.max(i - 1, 0)]);

  const finish = async () => {
    await api.setConfig({ onboarded: true }).catch(() => undefined);
    refresh();
    onDone();
  };

  return (
    <div className="wizard">
      <section className="wizard__panel" aria-labelledby="wiz-title">
        <div className="wizard__top">
          <div className="wizard__dots" aria-label={`Paso ${i + 1} de ${STEPS.length}`} role="img">
            {STEPS.map((s, n) => <span key={s} className={"wizard__dot" + (n <= i ? " is-on" : "")} />)}
          </div>
          {step !== "listo" ? <Button kind="quiet" onClick={finish}>saltar el asistente</Button> : null}
        </div>
        {step === "hola" && <Hello onNext={next} />}
        {step === "larpcity" && <PortStep ov={ov} refresh={refresh} onNext={next} onBack={back} />}
        {step === "juego" && <GameStep refresh={refresh} onNext={next} onBack={back} />}
        {step === "pc" && <PcStep ov={ov} refresh={refresh} onNext={next} onBack={back} />}
        {step === "mando" && <InputStep ov={ov} refresh={refresh} onNext={next} onBack={back} />}
        {step === "listo" && <Done onFinish={finish} />}
      </section>
    </div>
  );
}

function Foot({ onBack, onNext, nextLabel = "siguiente", nextDisabled, busy }: { onBack?: () => void; onNext: () => void; nextLabel?: string; nextDisabled?: boolean; busy?: boolean }) {
  return (
    <div className="wizard__foot">
      {onBack ? <Button kind="quiet" onClick={onBack}>atrás</Button> : <span />}
      <Button kind="primary" onClick={onNext} disabled={nextDisabled} busy={busy}>{nextLabel}</Button>
    </div>
  );
}

function Hello({ onNext }: { onNext: () => void }) {
  return (
    <>
      <div className="wizard__sun" aria-hidden="true" />
      <h1 id="wiz-title">Bienvenido a Ocaso</h1>
      <p className="lead">En unos minutos te dejo el juego listo: busco LarpCity (o lo descargo), encuentro el juego, miro tu PC y pongo los ajustes que mejor le van. No borro nada tuyo.</p>
      <Foot onNext={onNext} nextLabel="empezar" />
    </>
  );
}

function PortStep({ ov, refresh, onNext, onBack }: { ov: Overview; refresh: () => void; onNext: () => void; onBack: () => void }) {
  const [ports, setPorts] = useState<PortsState | null>(null);
  const [found, setFound] = useState<string[] | null>(null);
  const [choice, setChoice] = useState<string>("");
  const [busy, setBusy] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [latest, setLatest] = useState<UpdateInfo | null>(null);
  const [progress, setProgress] = useState<{ done: number; total: number; stage: string } | null>(null);

  useEffect(() => {
    api.portsList().then((p) => { setPorts(p); if (p.active) setChoice(`port:${p.active}`); }).catch(() => setPorts({ ports: [], kinds: [], active: "" }));
    setBusy("detect");
    api.portsDetect().then((all) => { const f = all.filter((x) => x.kind === "larpcity").map((x) => x.path); setFound(f); setChoice((c) => c || (f[0] ? `path:${f[0]}` : "download")); }).catch(() => setFound([])).finally(() => setBusy(null));
    api.portsLatest().then(setLatest).catch(() => setLatest(null));
    const un = listen<[number, number, string]>("port-progress", (e) => setProgress({ done: e.payload[0], total: e.payload[1], stage: e.payload[2] })).catch(() => () => undefined);
    return () => { un.then((f) => f()); };
  }, []);

  const go = async () => {
    setErr(null);
    try {
      if (choice.startsWith("port:")) {
        await api.portsActivate(choice.slice(5));
      } else if (choice.startsWith("path:")) {
        await api.portsAdd(choice.slice(5));
      } else if (choice === "pick") {
        const dir = await open({ directory: true, title: "La carpeta de LarpCity (la que tiene bin\\larp.exe)" });
        if (typeof dir !== "string") return;
        setBusy("add");
        await api.portsAdd(dir);
      } else if (choice === "download") {
        const dir = await open({ directory: true, title: "¿Dónde instalo LarpCity? (necesita unos 3 GB libres)" });
        if (typeof dir !== "string") return;
        setBusy("install");
        await api.portsInstall("larpcity", dir);
      }
      refresh();
      onNext();
    } catch (e) {
      setErr(errText(e));
    } finally {
      setBusy(null);
      setProgress(null);
    }
  };

  const mine = (ports?.ports ?? []).filter((p) => p.managed);
  const sizeGb = latest?.asset ? fmt1(latest.asset.size / 1073741824) : null;
  const pct = progress && progress.total ? Math.min(100, (progress.done / progress.total) * 100) : 0;

  return (
    <>
      <h1 id="wiz-title">LarpCity</h1>
      <p className="lead">LarpCity es el programa que hace funcionar el juego en tu PC. Ocaso lo maneja por ti.</p>
      <fieldset className="options" disabled={busy === "install" || busy === "add"} style={{ border: 0, padding: 0, margin: 0 }}>
        <legend className="visually-hidden">Qué LarpCity usar</legend>
        {mine.map((p) => (
          <label key={p.id} className="option">
            <input type="radio" name="larp" checked={choice === `port:${p.id}`} onChange={() => setChoice(`port:${p.id}`)} />
            <span><span className="option__title">Usar {p.name}</span><span className="option__line">{p.ok ? p.root : `no se encuentra: ${p.error}`}</span></span>
          </label>
        ))}
        {(found ?? []).map((f) => (
          <label key={f} className="option">
            <input type="radio" name="larp" checked={choice === `path:${f}`} onChange={() => setChoice(`path:${f}`)} />
            <span><span className="option__title">Usar el que he encontrado</span><span className="option__line">{f}</span></span>
          </label>
        ))}
        <label className="option">
          <input type="radio" name="larp" checked={choice === "download"} onChange={() => setChoice("download")} />
          <span>
            <span className="option__title">Descargarlo e instalarlo ahora</span>
            <span className="option__line">De la página oficial de LarpCity en GitHub{latest ? `, versión ${latest.latest}` : ""}{sizeGb ? `, ${sizeGb} GB` : ""}. Compruebo que el archivo es el original antes de instalarlo.</span>
          </span>
        </label>
        <label className="option">
          <input type="radio" name="larp" checked={choice === "pick"} onChange={() => setChoice("pick")} />
          <span><span className="option__title">Ya lo tengo en otra carpeta</span><span className="option__line">Te dejo elegirla.</span></span>
        </label>
      </fieldset>
      {busy === "detect" ? <p className="muted">Buscando LarpCity en tu PC…</p> : null}
      {busy === "install" ? (
        <div className="progress" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(pct)} aria-label="Instalando LarpCity">
          <div className="progress__bar" style={{ transform: `scaleX(${pct / 100})` }} />
          <span className="progress__label">{progress?.stage ?? "preparando"} {progress?.total ? `${Math.round(pct)} %` : ""}</span>
        </div>
      ) : null}
      {err ? <Notice tone="error">{err}</Notice> : null}
      {!ov.root_ok && mine.length === 0 && found?.length === 0 ? <Notice>No he encontrado LarpCity en este PC. Lo más fácil es descargarlo.</Notice> : null}
      <Foot onBack={onBack} onNext={go} nextDisabled={!choice || busy !== null} busy={busy === "install" || busy === "add"} nextLabel={choice === "download" ? "descargar e instalar" : "siguiente"} />
    </>
  );
}

function GameStep({ refresh, onNext, onBack }: { refresh: () => void; onNext: () => void; onBack: () => void }) {
  const [ports, setPorts] = useState<PortsState | null>(null);
  const [found, setFound] = useState<string[] | null>(null);
  const [choice, setChoice] = useState("");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  const load = () => api.portsList().then(setPorts).catch(() => setPorts(null));
  useEffect(() => { load(); }, []);
  const active = ports?.ports.find((p) => p.active);

  const search = async () => {
    setBusy(true);
    setErr(null);
    try {
      const f = await api.gameFind();
      setFound(f);
      if (f[0]) setChoice(f[0]);
    } catch (e) {
      setErr(errText(e));
    } finally {
      setBusy(false);
    }
  };

  const save = async (dir: string) => {
    setBusy(true);
    setErr(null);
    try {
      await api.gameSetDir(dir);
      await load();
      refresh();
      onNext();
    } catch (e) {
      setErr(errText(e));
    } finally {
      setBusy(false);
    }
  };

  const pick = async () => {
    const dir = await open({ directory: true, title: "La carpeta del juego (la que tiene game_scarlett_master.exe)" });
    if (typeof dir === "string") await save(dir);
  };

  if (!ports) return <p className="muted">Cargando…</p>;
  if (active?.game_ok) {
    return (
      <>
        <h1 id="wiz-title">El juego</h1>
        <Notice tone="ok">Encontrado en {active.game_dir}.</Notice>
        <Foot onBack={onBack} onNext={onNext} />
      </>
    );
  }
  return (
    <>
      <h1 id="wiz-title">¿Dónde está el juego?</h1>
      <p className="lead">LarpCity necesita la carpeta del juego de Xbox: la que tiene <code>game_scarlett_master.exe</code>. Ocaso no la modifica: solo apunta a ella.</p>
      {found === null ? (
        <div className="row"><Button kind="primary" onClick={search} busy={busy}>buscarlo en mi PC</Button><Button onClick={pick} disabled={busy}>elegir la carpeta yo</Button></div>
      ) : found.length ? (
        <fieldset className="options" style={{ border: 0, padding: 0, margin: 0 }}>
          <legend className="visually-hidden">Carpeta del juego</legend>
          {found.map((f) => (
            <label key={f} className="option">
              <input type="radio" name="game" checked={choice === f} onChange={() => setChoice(f)} />
              <span><span className="option__title">Usar esta</span><span className="option__line">{f}</span></span>
            </label>
          ))}
        </fieldset>
      ) : (
        <Notice tone="warn">No lo he encontrado. Si está en un disco externo, conéctalo y vuelve a buscar, o elige la carpeta tú.</Notice>
      )}
      {found !== null ? <div className="row"><Button kind="quiet" onClick={search} busy={busy}>buscar otra vez</Button><Button kind="quiet" onClick={pick} disabled={busy}>elegir la carpeta yo</Button></div> : null}
      {err ? <Notice tone="error">{err}</Notice> : null}
      <Foot onBack={onBack} onNext={() => (choice ? save(choice) : onNext())} nextLabel={choice ? "usar esta carpeta" : "lo haré luego"} busy={busy && !!choice} />
    </>
  );
}

function PcStep({ ov, refresh, onNext, onBack }: { ov: Overview; refresh: () => void; onNext: () => void; onBack: () => void }) {
  const [hw, setHw] = useState<Hardware | null>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => { api.hardware().then(setHw).catch((e) => setErr(errText(e))); }, []);
  const rec = hw ? recommend(hw) : null;

  const apply = async () => {
    if (!rec) return onNext();
    setBusy(true);
    setErr(null);
    try {
      await api.setConfig({ console: rec.console });
      if (ov.main_settings) await api.setSettings("main", rec.values);
      refresh();
      onNext();
    } catch (e) {
      setErr(errText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <h1 id="wiz-title">Tu PC</h1>
      {!rec ? <p className="muted">Mirando tu gráfica…</p> : (
        <>
          <p className="lead">{rec.gpu || "Gráfica sin identificar"}{rec.vramGb ? `, ${Math.round(rec.vramGb)} GB` : ""}. Te recomiendo esto:</p>
          <div className="cards">
            <div className="card card--sun"><span className="card__meta">consola</span><span className="card__title">Xbox Series {rec.console.toUpperCase()}</span></div>
            <div className="card card--sun"><span className="card__meta">perfil de gráficos</span><span className="card__title">{rec.preset.name}</span></div>
          </div>
          <ul className="plain">{rec.reasons.map((r) => <li key={r}>{r}</li>)}</ul>
          {rec.warning ? <Notice tone="warn">{rec.warning}</Notice> : null}
          {!ov.main_settings ? <Notice>El perfil de gráficos se puede aplicar cuando el juego haya arrancado una vez (Ayuda, «me va lento»). La consola sí la dejo puesta ya.</Notice> : null}
        </>
      )}
      {err ? <Notice tone="error">{err}</Notice> : null}
      <Foot onBack={onBack} onNext={apply} nextLabel="aplicar y seguir" busy={busy} nextDisabled={!rec} />
    </>
  );
}

function InputStep({ ov, refresh, onNext, onBack }: { ov: Overview; refresh: () => void; onNext: () => void; onBack: () => void }) {
  const [input, setInput] = useState(ov.config.input);
  const [busy, setBusy] = useState(false);
  const save = async () => {
    setBusy(true);
    try {
      await api.setConfig({ input, prompts: input === "pad" ? "auto" : input === "mnk" ? "keys" : "auto" });
      refresh();
    } finally {
      setBusy(false);
      onNext();
    }
  };
  const opts = [
    { v: "auto", t: "Las dos cosas", l: "Mando y teclado con ratón a la vez. Lo más cómodo si no lo tienes claro." },
    { v: "mnk", t: "Teclado y ratón", l: "El juego ignora el mando y enseña las teclas." },
    { v: "pad", t: "Mando", l: "El juego ignora teclado y ratón." },
  ] as const;
  return (
    <>
      <h1 id="wiz-title">¿Con qué juegas?</h1>
      <fieldset className="options" style={{ border: 0, padding: 0, margin: 0 }}>
        <legend className="visually-hidden">Cómo juegas</legend>
        {opts.map((o) => (
          <label key={o.v} className="option">
            <input type="radio" name="input" checked={input === o.v} onChange={() => setInput(o.v)} />
            <span><span className="option__title">{o.t}</span><span className="option__line">{o.l}</span></span>
          </label>
        ))}
      </fieldset>
      <Foot onBack={onBack} onNext={save} busy={busy} />
    </>
  );
}

function Done({ onFinish }: { onFinish: () => void }) {
  return (
    <>
      <div className="wizard__sun" aria-hidden="true" />
      <h1 id="wiz-title">Todo listo</h1>
      <p className="lead">La primera partida tarda más en cargar y va a tirones un rato: el juego está preparando sus gráficos para tu PC. Después ya va fino. Si algo falla, mira en <strong>Ayuda</strong>.</p>
      <Foot onNext={onFinish} nextLabel="ir a jugar" />
    </>
  );
}
