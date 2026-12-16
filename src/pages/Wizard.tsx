import { useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";
import { api, errText, fmt1, Hardware, Overview, PortsState, UpdateInfo } from "../api";
import { recommend } from "../recommend";
import { Button, Notice, Segmented } from "../ui";
import { lang, LANGS, setLang, t } from "../i18n";
import { LarpSetup } from "./LarpSetup";

// The first-run assistant: from nothing to "jugar" in five screens, each with one decision and a
// default that works. Everything it does can be changed later in Ports and Ajustes.

const STEPS = ["hola", "larpcity", "juego", "pc", "mando", "listo"] as const;
type Step = (typeof STEPS)[number];

export function Wizard({ ov, refresh, onDone }: { ov: Overview; refresh: () => void; onDone: () => void }) {
  const [step, setStep] = useState<Step>("hola");
  const [portId, setPortId] = useState<string | null>(null);
  const i = STEPS.indexOf(step);
  const next = () => setStep(STEPS[Math.min(i + 1, STEPS.length - 1)]);
  const back = () => setStep(STEPS[Math.max(i - 1, 0)]);
  // Each new step takes the focus to its title: the old buttons are gone, and a screen reader
  // announces the new step. Not on the first screen, where nothing was focused yet.
  const first = useRef(true);
  useEffect(() => {
    if (first.current) { first.current = false; return; }
    document.getElementById("wiz-title")?.focus({ preventScroll: true });
  }, [step]);

  const finish = async () => {
    await api.setConfig({ onboarded: true }).catch(() => undefined);
    refresh();
    onDone();
  };

  return (
    <div className="wizard">
      <section className="wizard__panel" aria-labelledby="wiz-title">
        <div className="wizard__top">
          <div className="wizard__dots" aria-label={t("Paso {n} de {total}", { n: i + 1, total: STEPS.length })} role="img">
            {STEPS.map((s, n) => <span key={s} className={"wizard__dot" + (n <= i ? " is-on" : "")} />)}
          </div>
          {step !== "listo" ? <Button kind="quiet" onClick={finish}>{t("saltar el asistente")}</Button> : null}
        </div>
        {step === "hola" && <Hello onNext={next} />}
        {step === "larpcity" && <PortStep ov={ov} refresh={refresh} onNext={(id) => { setPortId(id); next(); }} onBack={back} />}
        {step === "juego" && <GameStep portId={portId} refresh={refresh} onNext={next} onBack={back} />}
        {step === "pc" && <PcStep ov={ov} refresh={refresh} onNext={next} onBack={back} />}
        {step === "mando" && <InputStep ov={ov} refresh={refresh} onNext={next} onBack={back} />}
        {step === "listo" && <Done onFinish={finish} />}
      </section>
    </div>
  );
}

function Foot({ onBack, onNext, nextLabel = t("siguiente"), nextDisabled, busy }: { onBack?: () => void; onNext: () => void; nextLabel?: string; nextDisabled?: boolean; busy?: boolean }) {
  return (
    <div className="wizard__foot">
      {onBack ? <Button kind="quiet" onClick={onBack}>{t("atrás")}</Button> : <span />}
      <Button kind="primary" onClick={onNext} disabled={nextDisabled} busy={busy}>{nextLabel}</Button>
    </div>
  );
}

function Hello({ onNext }: { onNext: () => void }) {
  return (
    <>
      <div className="wizard__sun" aria-hidden="true" />
      <h1 id="wiz-title" tabIndex={-1}>{t("Bienvenido a Ocaso")}</h1>
      <p className="lead">{t("En unos minutos te dejo el juego listo: busco LarpCity (o lo descargo), encuentro el juego, miro tu PC y pongo los ajustes que mejor le van. No borro nada tuyo.")}</p>
      <Foot onNext={onNext} nextLabel={t("empezar")} />
      <div className="row" style={{ justifyContent: "center" }}>
        <span id="wiz-lang" className="visually-hidden">Idioma / Language</span>
        <Segmented name="wiz-lang" labelledBy="wiz-lang" value={lang} options={LANGS.map((l) => ({ value: l.id, label: l.name }))} onChange={(v) => setLang(v as typeof lang)} />
      </div>
    </>
  );
}

function PortStep({ ov, refresh, onNext, onBack }: { ov: Overview; refresh: () => void; onNext: (id: string | null) => void; onBack: () => void }) {
  const [ports, setPorts] = useState<PortsState | null>(null);
  const [found, setFound] = useState<string[] | null>(null);
  const [choice, setChoice] = useState<string>("");
  const [busy, setBusy] = useState<string | null>(null);
  const [detecting, setDetecting] = useState(true);
  const [err, setErr] = useState<string | null>(null);
  const [latest, setLatest] = useState<UpdateInfo | null>(null);
  const [progress, setProgress] = useState<{ done: number; total: number; stage: string } | null>(null);

  useEffect(() => {
    api.portsList().then((p) => { setPorts(p); if (p.active) setChoice(`port:${p.active}`); }).catch(() => setPorts({ ports: [], kinds: [], active: "" }));
    // The search only adds options: it never holds up «siguiente».
    api.portsDetect().then((all) => { const f = all.filter((x) => x.kind === "larpcity").map((x) => x.path); setFound(f); setChoice((c) => c || (f[0] ? `path:${f[0]}` : "download")); }).catch(() => setFound([])).finally(() => setDetecting(false));
    api.portsLatest().then(setLatest).catch(() => setLatest(null));
    const un = listen<[number, number, string]>("port-progress", (e) => setProgress({ done: e.payload[0], total: e.payload[1], stage: e.payload[2] })).catch(() => () => undefined);
    return () => { un.then((f) => f()); };
  }, []);

  const go = async () => {
    setErr(null);
    try {
      let st: PortsState | null = null;
      if (choice.startsWith("port:")) {
        st = await api.portsActivate(choice.slice(5));
      } else if (choice.startsWith("path:")) {
        st = await api.portsAdd(choice.slice(5));
      } else if (choice === "pick") {
        const dir = await open({ directory: true, title: t("La carpeta de LarpCity (la que tiene bin\\larp.exe)") });
        if (typeof dir !== "string") return;
        setBusy("add");
        st = await api.portsAdd(dir);
      } else if (choice === "download") {
        const dir = await open({ directory: true, title: t("¿Dónde instalo LarpCity? (necesita unos 3 GB libres)") });
        if (typeof dir !== "string") return;
        setBusy("install");
        st = await api.portsInstall("larpcity", dir);
      }
      refresh();
      // The LarpCity just chosen: the one installed, else the active one, else the one just added.
      const larp = (st?.ports ?? []).filter((p) => p.managed);
      onNext(st?.installed || st?.active || larp[larp.length - 1]?.id || null);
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
      <h1 id="wiz-title" tabIndex={-1}>LarpCity</h1>
      <p className="lead">{t("LarpCity es el programa que hace funcionar el juego en tu PC. Ocaso lo maneja por ti.")}</p>
      <fieldset className="options" disabled={busy === "install" || busy === "add"} style={{ border: 0, padding: 0, margin: 0 }}>
        <legend className="visually-hidden">{t("Qué LarpCity usar")}</legend>
        {mine.map((p) => (
          <label key={p.id} className="option">
            <input type="radio" name="larp" checked={choice === `port:${p.id}`} onChange={() => setChoice(`port:${p.id}`)} />
            <span><span className="option__title">{t("Usar {name}", { name: p.name })}</span><span className="option__line">{p.ok ? p.root : t("no se encuentra: {error}", { error: t(p.error ?? "") })}</span></span>
          </label>
        ))}
        {(found ?? []).map((f) => (
          <label key={f} className="option">
            <input type="radio" name="larp" checked={choice === `path:${f}`} onChange={() => setChoice(`path:${f}`)} />
            <span><span className="option__title">{t("Usar el que he encontrado")}</span><span className="option__line">{f}</span></span>
          </label>
        ))}
        <label className="option">
          <input type="radio" name="larp" checked={choice === "download"} onChange={() => setChoice("download")} />
          <span>
            <span className="option__title">{t("Descargarlo e instalarlo ahora")}</span>
            <span className="option__line">{t("De la página oficial de LarpCity en GitHub{extra}. Compruebo que el archivo es el original antes de instalarlo.", { extra: (latest ? t(", versión {v}", { v: latest.latest }) : "") + (sizeGb ? `, ${sizeGb} GB` : "") })}</span>
          </span>
        </label>
        <label className="option">
          <input type="radio" name="larp" checked={choice === "pick"} onChange={() => setChoice("pick")} />
          <span><span className="option__title">{t("Ya lo tengo en otra carpeta")}</span><span className="option__line">{t("Te dejo elegirla.")}</span></span>
        </label>
      </fieldset>
      {detecting ? <p className="muted">{t("Buscando más LarpCity en tu PC…")}</p> : null}
      {busy === "install" ? (
        <div className="progress" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(pct)} aria-label={t("Instalando LarpCity")}>
          <div className="progress__bar" style={{ transform: `scaleX(${pct / 100})` }} />
          <span className="progress__label">{progress?.stage ? t(progress.stage) : t("preparando")} {progress?.total ? `${Math.round(pct)} %` : ""}</span>
        </div>
      ) : null}
      {err ? <Notice tone="error">{t(err)}</Notice> : null}
      {!ov.root_ok && mine.length === 0 && found?.length === 0 ? <Notice>{t("No he encontrado LarpCity en este PC. Lo más fácil es descargarlo.")}</Notice> : null}
      <Foot onBack={onBack} onNext={go} nextDisabled={!choice || busy !== null} busy={busy === "install" || busy === "add"} nextLabel={choice === "download" ? t("descargar e instalar") : t("siguiente")} />
    </>
  );
}

function GameStep({ portId, refresh, onNext, onBack }: { portId: string | null; refresh: () => void; onNext: () => void; onBack: () => void }) {
  const [ready, setReady] = useState(false);
  return (
    <>
      <h1 id="wiz-title" tabIndex={-1}>{t("Configurar LarpCity")}</h1>
      <p className="lead">{t("Lo que haría su configure.cmd, hecho desde aquí: decirle dónde está el juego y preparar el driver de NVIDIA.")}</p>
      <LarpSetup id={portId} activate onChange={(st) => { if (st.ready !== ready) { setReady(st.ready); refresh(); } }} />
      <Foot onBack={onBack} onNext={onNext} nextLabel={ready ? t("siguiente") : t("lo haré luego")} />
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
      <h1 id="wiz-title" tabIndex={-1}>{t("Tu PC")}</h1>
      {!rec ? (err ? null : <p className="muted">{t("Mirando tu gráfica…")}</p>) : (
        <>
          <p className="lead">{t("{gpu}{vram}. Te recomiendo esto:", { gpu: rec.gpu || t("Gráfica sin identificar"), vram: rec.vramGb ? `, ${Math.round(rec.vramGb)} GB` : "" })}</p>
          <div className="cards">
            <div className="card card--sun"><span className="card__meta">{t("consola")}</span><span className="card__title">Xbox Series {rec.console.toUpperCase()}</span></div>
            <div className="card card--sun"><span className="card__meta">{t("perfil de gráficos")}</span><span className="card__title">{t(rec.preset.name)}</span></div>
          </div>
          <ul className="plain">{rec.reasons.map((r) => <li key={r}>{t(r)}</li>)}</ul>
          {rec.warning ? <Notice tone="warn">{t(rec.warning)}</Notice> : null}
          {!ov.main_settings ? <Notice>{t("El perfil de gráficos se puede aplicar cuando el juego haya arrancado una vez (Ayuda, «me va lento»). La consola sí la dejo puesta ya.")}</Notice> : null}
        </>
      )}
      {err ? <Notice tone="error">{t(err)}</Notice> : null}
      <Foot onBack={onBack} onNext={apply} nextLabel={rec ? t("aplicar y seguir") : t("siguiente")} busy={busy} nextDisabled={!rec && !err} />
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
    { v: "auto", t: t("Las dos cosas"), l: t("Mando y teclado con ratón a la vez. Lo más cómodo si no lo tienes claro.") },
    { v: "mnk", t: t("Teclado y ratón"), l: t("El juego ignora el mando y enseña las teclas.") },
    { v: "pad", t: t("Mando"), l: t("El juego ignora teclado y ratón.") },
  ] as const;
  return (
    <>
      <h1 id="wiz-title" tabIndex={-1}>{t("¿Con qué juegas?")}</h1>
      <fieldset className="options" style={{ border: 0, padding: 0, margin: 0 }}>
        <legend className="visually-hidden">{t("Cómo juegas")}</legend>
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
      <h1 id="wiz-title" tabIndex={-1}>{t("Todo listo")}</h1>
      <p className="lead">{t("La primera partida tarda más en cargar y va a tirones un rato: el juego está preparando sus gráficos para tu PC. Después ya va fino. Si algo falla, mira en {help}.", { help: t("Ayuda") })}</p>
      <Foot onNext={onFinish} nextLabel={t("ir a jugar")} />
    </>
  );
}
