import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { errText, ProfileKey } from "../api";
import { t } from "../i18n";
import { Button, Notice, PageHead, Segmented, Skeleton } from "../ui";
import { RuntimeStatus, RuntimesView, vodkaApi } from "../api-vodka-graphics";

// VODKA's runtime components, one by one: state checked by SHA-256, compatibility with the card,
// and install / repair / update / remove / restore, each a transaction in the backend (runtimes.rs).

const ABOUT: Record<string, string> = {
  agility: t("La versión de Direct3D 12 con la que arranca VODKA. Hace falta siempre."),
  sdl: t("Ventana, teclado y mandos. Hace falta siempre."),
  dlss: t("El escalado DLSS de NVIDIA. Lo usa el escalado por defecto en una RTX."),
  "dlss-rr": t("Ray Reconstruction de DLSS: limpia el ruido del trazado de rayos. Solo si lo activas en gráficos."),
  "dlss-latewarp": t("Reflex 2 Frame Warp: lo pide la opción Frame Warp en una RTX."),
  "dlss-nr": t("Neural Rendering para RTX 50, el modelo firmado por NVIDIA."),
  "dlss-nr-compat": t("Neural Rendering para RTX 20, 30 y 40: una compilación de la comunidad (openNR), no firmada por NVIDIA. Ocaso solo la acepta si coincide con el SHA-256 que fija VODKA 0.7.5."),
  fsr: t("FSR de AMD: escalado y generación de frames en cualquier gráfica."),
  xess: t("XeSS de Intel: escalado y generación de frames. Solo si eliges XeSS."),
  streamline: t("Streamline de NVIDIA: lo usan la generación de frames DLSS y Reflex."),
};

const TRUST: Record<RuntimeStatus["trust"], string> = {
  pin: t("Se comprueba su SHA-256."),
  signed: t("Se comprueba su SHA-256 y que su firma digital sea válida."),
  nvidia: t("Se comprueba su SHA-256 y que lo firme NVIDIA Corporation."),
  unsigned_pinned: t("No lo firma NVIDIA: solo se acepta con el SHA-256 exacto de VODKA 0.7.5."),
};

function stateText(s: RuntimeStatus): { tone: "ok" | "bad" | ""; text: string } {
  if (s.state === "ok") return { tone: "ok", text: t("instalado") };
  if (s.state === "missing") return { tone: "", text: t("no instalado") };
  if (s.state === "partial") return { tone: "bad", text: t("incompleto") };
  return { tone: "bad", text: t("dañado o de otra versión") };
}

export function Runtimes({ running }: { running: boolean }) {
  const [profile, setProfile] = useState<ProfileKey>("main");
  const [view, setView] = useState<RuntimesView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [msg, setMsg] = useState<{ tone: "ok" | "error"; text: string } | null>(null);
  const [progress, setProgress] = useState<{ done: number; total: number; stage: string } | null>(null);
  const [signatures, setSignatures] = useState(false);

  const load = (sig = signatures) => {
    setError(null);
    vodkaApi.runtimes(profile, sig).then(setView).catch((e) => setError(t(errText(e))));
  };
  useEffect(() => { setView(null); load(); }, [profile]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) return;
    const un = listen<[number, number, string]>("runtime-progress", (e) => setProgress({ done: e.payload[0], total: e.payload[1], stage: e.payload[2] }));
    return () => { un.then((f) => f()); };
  }, []);

  async function act(id: string, action: "install" | "remove" | "restore") {
    setBusy(id + action);
    setMsg(null);
    setProgress(null);
    try {
      setMsg({ tone: "ok", text: t(await vodkaApi.runtimeAction(id, action)) });
      load();
    } catch (e) {
      setMsg({ tone: "error", text: t(errText(e)) });
    } finally {
      setBusy(null);
      setProgress(null);
    }
  }

  const needed = new Map((view?.needs ?? []).map((n) => [n.id, n]));
  const card = view?.card;

  return (
    <div className="page">
      <PageHead
        title={t("componentes de VODKA")}
        line={t("Los archivos que VODKA no trae y descarga de quien los publica. Cada uno se comprueba con el SHA-256 de VODKA 0.7.5 antes de usarlo; si algo falla, se queda lo que había.")}
        actions={
          <Segmented name={t("perfil de ajustes")} value={profile} onChange={(v) => setProfile(v as ProfileKey)}
            options={[{ value: "main", label: t("historia") }, { value: "sandbox", label: t("sandbox") }]} />
        }
      />
      {running ? <Notice tone="warn">{t("El juego está abierto: ciérralo para cambiar componentes.")}</Notice> : null}
      {error ? <Notice tone="error">{error}</Notice> : null}
      {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}
      {progress ? (
        <div className="progress" role="progressbar" aria-valuemin={0} aria-valuemax={progress.total || undefined} aria-valuenow={progress.total ? progress.done : undefined}>
          <div className="progress__bar" style={{ width: progress.total ? `${Math.min(100, (progress.done / progress.total) * 100)}%` : "100%" }} />
          <span className="progress__label">{t(progress.stage)} {progress.total ? `${Math.round(progress.done / 1048576)} / ${Math.round(progress.total / 1048576)} MB` : ""}</span>
        </div>
      ) : null}
      {!view && !error ? <Skeleton rows={8} /> : null}

      {view && card ? (
        <>
          <p className="muted">
            {card.name || t("gráfica sin identificar")}
            {card.rtx_gen ? " · " + t("RTX serie {g}", { g: card.rtx_gen }) : ""}
            {card.driver_text ? " · " + t("driver {d}", { d: card.driver_text }) : ""}
            {card.vram_mb ? " · " + t("{gb} GB de VRAM", { gb: (card.vram_mb / 1024).toFixed(0) }) : ""}
          </p>
          {view.needs.some((n) => !n.ready) ? (
            <Notice tone="warn">{t("Para tus ajustes actuales faltan: {list}.", { list: view.needs.filter((n) => !n.ready).map((n) => `${n.title} (${t(n.why)})`).join(", ") })}</Notice>
          ) : <Notice tone="ok">{t("Tienes todo lo que piden tus ajustes actuales.")}</Notice>}

          <div className="row">
            <Button kind="quiet" onClick={() => { setSignatures(true); load(true); }} disabled={signatures}>{t("comprobar también las firmas digitales")}</Button>
          </div>

          <div className="cards">
            {view.items.map((s) => {
              const st = stateText(s);
              const need = needed.get(s.id);
              const cantRun = s.compat.state === "no";
              return (
                <article key={s.id} className="card" aria-labelledby={`rt-${s.id}`}>
                  <h2 id={`rt-${s.id}`} className="card__title">{s.title}</h2>
                  <p className="card__meta">
                    <span className={`pill${st.tone ? " pill--" + st.tone : ""}`}>{st.text}</span>{" "}
                    <span className="pill">{t("versión {v}", { v: s.version })}</span>{" "}
                    {s.default ? <span className="pill">{t("necesario para jugar")}</span> : <span className="pill">{t("opcional")}</span>}{" "}
                    {need ? <span className="pill pill--sun">{t("lo piden tus ajustes")}</span> : null}
                  </p>
                  <p className="card__line">{ABOUT[s.id] ?? ""}</p>
                  <p className="card__line">
                    <span className={`pill${s.compat.state === "ok" ? " pill--ok" : s.compat.state === "unknown" ? "" : " pill--bad"}`}>
                      {s.compat.state === "ok" ? t("compatible") : s.compat.state === "driver" ? t("driver antiguo") : s.compat.state === "no" ? t("no compatible") : t("compatibilidad desconocida")}
                    </span>{" "}
                    <span className="muted">{t(s.compat.reason)}</span>
                  </p>
                  {s.trust === "unsigned_pinned" ? <Notice tone="warn">{t("Este archivo no está firmado por NVIDIA. Ocaso no relaja ninguna comprobación por él: solo lo instala si su SHA-256 es exactamente el que fija VODKA 0.7.5.")}</Notice> : null}
                  <p className="card__line muted">
                    {TRUST[s.trust]} {t("Origen: {o}.", { o: s.origin })} {t("Carpeta: {f}.", { f: s.folder || t("junto a vodka.exe") })}
                  </p>
                  {s.missing.length ? <p className="card__line muted">{t("Falta: {list}", { list: s.missing.join(", ") })}</p> : null}
                  {s.damaged.length ? <p className="card__line">{t("No coincide con su SHA-256: {list}", { list: s.damaged.join(", ") })}</p> : null}
                  {s.signature && s.signature !== "valid" ? <Notice tone="error">{t(s.signature.replace(/^invalid: /, ""))}</Notice> : null}
                  {s.signature === "valid" ? <p className="card__line"><span className="pill pill--ok">{t("firma digital válida")}</span></p> : null}
                  <div className="card__actions row">
                    {s.state !== "ok" ? (
                      <Button kind={need ? "primary" : "secondary"} onClick={() => act(s.id, "install")} busy={busy === s.id + "install"} disabled={running || !!busy || cantRun}>
                        {s.state === "missing" ? t("instalar") : s.state === "damaged" ? t("reparar o actualizar") : t("completar")}
                      </Button>
                    ) : (
                      <Button kind="quiet" onClick={() => act(s.id, "install")} busy={busy === s.id + "install"} disabled={running || !!busy}>{t("volver a instalar")}</Button>
                    )}
                    {!s.default && s.state !== "missing" ? <Button kind="quiet" onClick={() => act(s.id, "remove")} busy={busy === s.id + "remove"} disabled={running || !!busy}>{t("quitar")}</Button> : null}
                    {s.can_restore ? <Button kind="quiet" onClick={() => act(s.id, "restore")} busy={busy === s.id + "restore"} disabled={running || !!busy}>{t("restaurar el anterior")}</Button> : null}
                  </div>
                </article>
              );
            })}
          </div>
          <p className="muted">{t("No se ofrecen MFG-Unlocker ni el acelerador INT8: son de terceros y cambian archivos de NVIDIA.")}</p>
        </>
      ) : null}
    </div>
  );
}
