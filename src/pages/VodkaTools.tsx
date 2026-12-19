import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { ask } from "../confirm";
import { errText, fmtInt } from "../api";
import { Finding, mb, PrepMode, PrepResult, PrepState, ShaderStatus, VodkaDiagnosis, vodkaTools } from "../api-vodka-tools";
import { LOCALE, t } from "../i18n";
import { Button, Notice, Readout, Segmented, Skeleton, useLoad } from "../ui";

// VODKA's part of Diagnóstico: its shader cache and shader-replace (shaders.rs), its own shader
// preparation with live progress, why the last game ended and the PC's memory (vodka_diag.rs).
// Nothing here deletes the cache; repairing shader-replace keeps every file it replaces.

const SEVERITY: Record<Finding["severity"], string> = { fail: t("fallo"), warn: t("revisar"), info: t("info") };
const PAGE_LABEL: Record<string, string> = {
  graficos: t("ir a gráficos"), rendimiento: t("ver qué programas pesan"), ports: t("ir a ports"), diagnostico: t("ir a diagnóstico"),
};

const PACK_TEXT: Record<string, { status: "ok" | "warn" | "fail" | "info"; text: string }> = {
  ok: { status: "ok", text: t("Coincide con la huella SHA-256 que publica VODKA {v}: son los shaders oficiales completos.") },
  retirados: { status: "warn", text: t("Son los oficiales, pero quedan shaders que VODKA ya retiró: VODKA los salta, y reparar los aparta.") },
  sin_carpeta: { status: "fail", text: t("No está la carpeta shader-replace: VODKA no arranca sin ella. Vuelve a instalar VODKA desde «ports».") },
  ajenos: { status: "fail", text: t("Hay shaders de otro paquete mezclados (por ejemplo de ReVIctory): pueden romper la imagen. Reparar los aparta sin borrarlos.") },
  incompleto: { status: "fail", text: t("Faltan archivos del paquete oficial.") },
  distinto: { status: "fail", text: t("Están todos los archivos, pero alguno no es el oficial: no coincide con la huella de VODKA {v}.") },
  sin_verificar: { status: "info", text: t("Ocaso conoce las huellas de VODKA {v}; con tu versión no puede comprobar el contenido, solo que están los archivos.") },
};

const OUTCOME: Record<string, string> = {
  hecho: t("Shaders y pipelines preparados."),
  rapido_hecho: t("Shaders traducidos. Los pipelines se compilarán al jugar."),
  con_saltados: t("Preparado, con algunos shaders que VODKA saltó (abajo, el motivo)."),
  mesh_no_soportado: t("Preparado. Tu gráfica no admite algunos pipelines de malla: es normal en algunas tarjetas."),
  pipelines_fallidos: t("Algunos pipelines no se pudieron comprobar: se compilarán durante la partida."),
  sin_pipelines: t("Se tradujeron los shaders pero no salió ningún pipeline: mira el registro de la preparación."),
  sin_shaders: t("VODKA no encontró shaders en la carpeta del juego: revisa la carpeta del juego en «ports»."),
  nada_traducido: t("No se pudo traducir ningún shader: mira el registro de la preparación."),
  errores_cache: t("VODKA no pudo escribir parte de la caché: mira el espacio libre del disco y el registro."),
  version_antigua: t("Este vodka.exe no conoce ese modo de preparación: actualiza VODKA."),
  resumen_raro: t("VODKA terminó, pero su resumen no cuadra: mira el registro de la preparación."),
  sin_resumen: t("VODKA terminó sin dar su resumen: mira el registro de la preparación."),
  cancelado: t("Preparación cancelada. Lo ya preparado se queda guardado."),
  fallo: t("La preparación se cortó antes de terminar. Lo ya preparado se queda guardado: puedes volver a empezar."),
};

const MODE_HINT: Record<PrepMode, string> = {
  full: t("Traduce los shaders y compila todos los pipelines: el que más tarda y el que menos tirones deja. Es el que usa VODKA por defecto."),
  balanced: t("Traduce los shaders y calienta los pipelines con tus ajustes de juego."),
  fast: t("Solo traduce los shaders; los pipelines se compilan mientras juegas."),
};

const gb = (b: number) => `${(b / 1024 ** 3).toLocaleString(LOCALE, { maximumFractionDigits: 1 })} GB`;
const mins = (ms: number) => { const s = Math.round(ms / 1000); return s < 60 ? `${s} s` : `${Math.floor(s / 60)} min ${s % 60} s`; };

export function FindingList({ items }: { items: Finding[] }) {
  return (
    <ul className="checks">
      {items.map((f) => (
        <li key={f.id + f.cause} className={`check check--${f.severity}`}>
          <span className="check__status">{SEVERITY[f.severity]}</span>
          <div className="check__body">
            <h3 className="check__title">{t(f.cause)}</h3>
            {f.fixes.length ? <ol>{f.fixes.map((x) => <li key={x}>{t(x)}</li>)}</ol> : null}
            {f.evidence.length ? (
              <details className="disclosure">
                <summary>{t("lo que dice el registro")}</summary>
                <pre className="logbox" tabIndex={0}>{f.evidence.join("\n")}</pre>
              </details>
            ) : null}
          </div>
          {f.page && PAGE_LABEL[f.page] ? <a className="btn btn--quiet" href={`#${f.page}`}><span>{PAGE_LABEL[f.page]}</span></a> : <span />}
        </li>
      ))}
    </ul>
  );
}

function PrepProgress({ s }: { s: PrepState }) {
  const pct = s.total > 0 ? Math.min(100, (s.done / s.total) * 100) : 0;
  const label = s.scanning
    ? t("buscando shaders: {files} archivos, {unique} shaders distintos", { files: fmtInt(s.files), unique: fmtInt(s.unique) })
    : s.total > 0 ? t("{done} de {total}", { done: fmtInt(s.done), total: fmtInt(s.total) }) : t("arrancando VODKA");
  return (
    <div className="stack">
      <div className="progress" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(pct)} aria-label={t("preparación de shaders")}>
        <div className="progress__bar" style={{ transform: `scaleX(${pct / 100})` }} />
        <span className="progress__label">{label} {s.total > 0 && !s.scanning ? `${Math.round(pct)} %` : ""}</span>
      </div>
      <p className="field__hint" role="status">
        {t("Tiempo: {t}.", { t: mins(s.elapsed_ms) })}
        {s.limit ? " " + t("VODKA compila con menos trabajos a la vez por falta de memoria ({kind}: {n}).", { kind: s.limit[0] === "commit" ? t("memoria comprometida") : "RAM", n: s.limit[1] }) : ""}
      </p>
    </div>
  );
}

function PrepSummary({ r }: { r: PrepResult }) {
  const s = r.state;
  return (
    <div className="stack">
      <Notice tone={r.ok ? "ok" : r.outcome === "cancelado" ? "info" : "warn"}>{OUTCOME[r.outcome] ?? t(r.outcome)}</Notice>
      {s.summary ? (
        <dl className="readouts">
          <Readout label={t("shaders preparados")} value={t("{p} de {t}", { p: fmtInt(s.prepared), t: fmtInt(s.total) })} />
          <Readout label={t("ya estaban en la caché")} value={fmtInt(s.cached)} />
          <Readout label={t("traducidos ahora")} value={fmtInt(s.translated)} />
          <Readout label={t("pipelines")} value={fmtInt(s.pipelines)} />
          <Readout label={t("saltados")} value={fmtInt(s.skipped)} />
          <Readout label={t("tiempo")} value={mins(s.wall_ms ?? s.elapsed_ms)} />
        </dl>
      ) : null}
      {s.skipped_reasons.length ? (
        <details className="disclosure">
          <summary>{t("por qué se saltaron")}</summary>
          <ul>{s.skipped_reasons.map((k) => <li key={k.reason}><code>{fmtInt(k.count)} × {k.reason}</code>{k.examples ? <span className="muted"> ({k.examples})</span> : null}</li>)}</ul>
        </details>
      ) : null}
      {s.failed_pipelines ? <p className="muted">{t("Pipelines que no se pudieron comprobar: {n}.", { n: fmtInt(s.failed_pipelines) })}</p> : null}
      {s.cache_errors ? <p className="muted">{t("Errores al escribir la caché: {n}.", { n: fmtInt(s.cache_errors) })}</p> : null}
      <p className="field__hint">{t("Registro completo: {path}", { path: r.log })}</p>
    </div>
  );
}

export function VodkaShaders({ running }: { running: boolean }) {
  const [deep, setDeep] = useState(false);
  const st = useLoad<ShaderStatus>(() => vodkaTools.shaderStatus(deep), [deep]);
  const [mode, setMode] = useState<PrepMode>("full");
  const [prep, setPrep] = useState<PrepState | null>(null);
  const [result, setResult] = useState<PrepResult | null>(null);
  const [busy, setBusy] = useState<"prep" | "repair" | null>(null);
  const [checking, setChecking] = useState<[number, number] | null>(null);
  const [msg, setMsg] = useState<{ tone: "ok" | "error" | "info"; text: string } | null>(null);

  useEffect(() => {
    const a = listen<PrepState>("shader-prep", (e) => setPrep(e.payload)).catch(() => () => undefined);
    const b = listen<[number, number]>("shader-check", (e) => setChecking(e.payload)).catch(() => () => undefined);
    return () => { a.then((f) => f()); b.then((f) => f()); };
  }, []);
  useEffect(() => { if (!st.loading) setChecking(null); }, [st.loading]);

  if (st.error) return <Notice tone="error">{t(st.error)}</Notice>;
  if (!st.data) return <Skeleton rows={4} />;
  const s = st.data;
  if (!s.vodka) return null;
  const c = s.cache;
  const p = s.pack;
  const pack = PACK_TEXT[p.verdict] ?? { status: "info", text: "" };
  const damaged = c.shaders.damaged.length + c.blobs.damaged.length;
  const badWarm = c.warm.filter((w) => !w.ok).length;
  const fmts = Object.entries(c.shaders.formats);
  const blocked = running || s.game_running;

  async function prepare() {
    setBusy("prep"); setMsg(null); setResult(null); setPrep(null);
    try { setResult(await vodkaTools.shaderPrepare(mode)); st.reload(); }
    catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); }
    finally { setBusy(null); }
  }

  async function repair(pick: boolean) {
    setMsg(null);
    let zip: string | null = null;
    if (pick) {
      const f = await open({ multiple: false, directory: false, title: t("El vodka-win64.zip oficial de tu versión"), filters: [{ name: "vodka-win64.zip", extensions: ["zip"] }] });
      if (!f || Array.isArray(f)) return;
      zip = f;
    } else {
      const ok = await ask(t("Ocaso descargará vodka-win64.zip {v} de la página oficial de VODKA en GitHub, sacará solo la carpeta shader-replace y la comprobará con la huella SHA-256 de VODKA antes de usarla. Lo que cambie se guarda en una copia; no se borra nada. ¿Seguir?", { v: t(s.pack_version) }), { title: t("Reparar shader-replace"), kind: "info", okLabel: t("descargar y reparar"), cancelLabel: t("cancelar") });
      if (!ok) return;
    }
    setBusy("repair");
    try {
      const r = await vodkaTools.shaderRepair(zip);
      setMsg({ tone: "ok", text: r.replaced.length + r.moved.length === 0 ? t("shader-replace ya estaba bien: no se ha cambiado nada.") : t("Reparado: {n} archivos repuestos y {m} apartados. Las copias de lo que había están en {dir}.", { n: r.replaced.length, m: r.moved.length, dir: r.kept_in }) });
      st.reload();
    } catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); }
    finally { setBusy(null); }
  }

  return (
    <section className="group" aria-labelledby="vk-shaders">
      <h2 id="vk-shaders">{t("shaders de VODKA")}</h2>
      <p className="group__line">{t("La caché de VODKA, sus shaders de reemplazo y su propia preparación de shaders. Comprobar solo lee; Ocaso nunca borra la caché.")}</p>
      {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}

      <ul className="checks">
        <li className={`check check--${pack.status}`}>
          <span className="check__status">{pack.status === "ok" ? t("bien") : SEVERITY[pack.status]}</span>
          <div className="check__body">
            <h3 className="check__title">shader-replace</h3>
            <p>{t("{found} de {expected} archivos del paquete oficial.", { found: p.found, expected: p.expected })} {t(pack.text, { v: t(s.pack_version) })}</p>
            {p.missing.length ? <p className="muted">{t("Faltan: {list}", { list: p.missing.slice(0, 8).join(", ") + (p.missing.length > 8 ? "…" : "") })}</p> : null}
            {p.orphan_sidecars.length ? <p className="muted">{t("Archivos de enlaces sin su shader: {list}", { list: p.orphan_sidecars.join(", ") })}</p> : null}
            {p.foreign.length ? <p className="muted">{t("De otro paquete: {list}", { list: p.foreign.slice(0, 8).join(", ") + (p.foreign.length > 8 ? "…" : "") })}</p> : null}
            {p.retired.length ? <p className="muted">{t("Retirados por VODKA: {list}", { list: p.retired.join(", ") })}</p> : null}
          </div>
          {p.verdict !== "ok" && p.verdict !== "sin_verificar" && p.verdict !== "" ? (
            <div className="row">
              <Button kind="secondary" onClick={() => repair(false)} busy={busy === "repair"} disabled={busy !== null || blocked}>{t("reparar")}</Button>
              <Button kind="quiet" onClick={() => repair(true)} disabled={busy !== null || blocked}>{t("usar un zip que ya tengo")}</Button>
            </div>
          ) : <span />}
        </li>
        <li className={`check check--${damaged || badWarm ? "warn" : c.exists ? "ok" : "info"}`}>
          <span className="check__status">{damaged || badWarm ? t("revisar") : c.exists ? t("bien") : t("info")}</span>
          <div className="check__body">
            <h3 className="check__title">{t("caché de shaders")}</h3>
            {!c.exists ? <p>{t("Aún no hay caché: la primera partida o la preparación la crean.")}</p> : (
              <>
                <p>
                  {t("{n} traducciones ({size})", { n: fmtInt(c.shaders.files), size: gb(c.shaders.bytes) })}
                  {fmts.length ? ` · ${fmts.map(([f, n]) => `${f}: ${fmtInt(n)}`).join(", ")}` : ""}
                  {" · "}{t("{n} pipelines guardados ({size})", { n: fmtInt(c.blobs.files), size: gb(c.blobs.bytes) })}
                  {" · "}{t("total {size}", { size: gb(c.total_bytes) })}
                </p>
                <p>{c.reusable
                  ? t("Las traducciones están en el formato VSH5 que lee tu VODKA: se reaprovechan. Si una versión nueva cambia shaders, según sus notas solo rehace esos la primera vez.")
                  : c.shaders.files ? t("Las traducciones son de un formato anterior: VODKA las ignora y las vuelve a traducir una vez. No hace falta borrarlas.") : ""}</p>
                {damaged ? <p>{t("{n} archivos dañados o a medias: VODKA los toma como ausentes y los rehace. No hace falta tocarlos.", { n: fmtInt(damaged) })}</p> : null}
                {c.shaders.leftovers + c.blobs.leftovers ? <p className="muted">{t("{n} archivos temporales de una escritura cortada (el juego se cerró mientras guardaba).", { n: fmtInt(c.shaders.leftovers + c.blobs.leftovers) })}</p> : null}
                {badWarm ? <p>{t("{n} listas de pipelines calientes no pasan su comprobación: VODKA las rehace.", { n: badWarm })}</p> : null}
                {c.old_warm ? <p className="muted">{t("{n} listas de pipelines de versiones antiguas que VODKA 0.7 ya no lee.", { n: c.old_warm })}</p> : null}
                {!deep ? <p className="field__hint">{t("Esta mirada rápida lee una muestra. La comprobación completa lee y calcula la huella de cada archivo.")}</p> : null}
              </>
            )}
            {st.loading && checking ? <p className="field__hint" role="status">{t("Comprobando {done} de {total}…", { done: fmtInt(checking[0]), total: fmtInt(checking[1]) })}</p> : null}
          </div>
          {!deep && c.exists ? <Button kind="quiet" onClick={() => setDeep(true)} busy={st.loading}>{t("comprobar todo")}</Button> : <span />}
        </li>
      </ul>

      <h3>{t("preparar shaders antes de jugar")}</h3>
      <p className="group__line">{t("Ocaso pide a VODKA que prepare la caché como lo hace su launcher (vodka.exe prepare-shaders), con su progreso real. Lo que ya está preparado no se repite, y puedes cancelar cuando quieras.")}</p>
      <span className="field__label" id="vk-mode">{t("modo")}</span>
      <Segmented name="vk-mode" labelledBy="vk-mode" value={mode} disabled={busy !== null} onChange={(v) => setMode(v as PrepMode)}
        options={[{ value: "full", label: t("completo") }, { value: "balanced", label: t("equilibrado") }, { value: "fast", label: t("rápido") }]} />
      <p className="field__hint">{MODE_HINT[mode]}</p>
      <div className="row">
        <Button kind="primary" onClick={prepare} busy={busy === "prep"} disabled={busy !== null || blocked || s.preparing}>{t("preparar shaders")}</Button>
        {busy === "prep" ? <Button kind="quiet" onClick={() => vodkaTools.shaderCancel()}>{t("cancelar")}</Button> : null}
      </div>
      {blocked ? <p className="field__hint">{t("Cierra el juego para preparar o reparar.")}</p> : null}
      {busy === "prep" ? <PrepProgress s={prep ?? ({ done: 0, total: 0, scanning: false, files: 0, unique: 0, limit: null, elapsed_ms: 0 } as unknown as PrepState)} /> : null}
      {result ? <PrepSummary r={result} /> : null}
    </section>
  );
}

export function VodkaWhy({ code }: { code?: number | null }) {
  const d = useLoad<VodkaDiagnosis>(() => vodkaTools.diagnosis(code ?? null), [code]);
  if (d.error) return <Notice tone="error">{t(d.error)}</Notice>;
  if (!d.data) return <Skeleton rows={3} />;
  const v = d.data;
  if (!v.vodka) return null;
  const tele = v.telemetry;
  const m = v.memory;
  return (
    <>
      <section className="group" aria-labelledby="vk-why">
        <h2 id="vk-why">{t("cómo acabó la última partida de VODKA")}</h2>
        {!v.log_found ? <p className="muted">{t("Aún no hay registro: aparecerá tras la primera partida.")}</p> : null}
        {v.log_found && !v.findings.length ? <p className="muted">{t("El registro y el de cierres no muestran ningún fallo conocido.")}</p> : null}
        {v.findings.length ? <FindingList items={v.findings} /> : null}
        {v.crash ? (
          <details className="disclosure">
            <summary>{t("registro de cierres de VODKA ({date})", { date: new Date(v.crash.unix * 1000).toLocaleString(LOCALE) })}</summary>
            <pre className="logbox" tabIndex={0}>{v.crash.text}</pre>
          </details>
        ) : null}
        {tele ? (
          <dl className="readouts">
            <Readout label={t("memoria del juego (máx.)")} value={mb(tele.max_ram_mb)} />
            <Readout label={t("memoria comprometida del juego (máx.)")} value={mb(tele.max_committed_mb)} />
            <Readout label={t("RAM libre del PC (mín.)")} value={mb(tele.min_pc_ram_free_mb)} />
            <Readout label={t("memoria comprometida libre (mín.)")} value={mb(tele.min_pc_commit_free_mb)} />
            <Readout label={t("memoria de vídeo usada / presupuesto")} value={`${mb(tele.card_mb)} / ${mb(tele.budget_mb)}`} />
          </dl>
        ) : null}
      </section>

      <section className="group" aria-labelledby="vk-mem">
        <h2 id="vk-mem">{t("memoria del PC para VODKA")}</h2>
        <p className="group__line">{t("Lo que el launcher de VODKA mira antes de jugar: 16 GB de RAM, archivo de paginación administrado por Windows, 20 GB libres y la memoria de la gráfica.")}</p>
        <dl className="readouts">
          <Readout label="RAM" value={t("{total}, {free} libres", { total: mb(m.ram_mb), free: mb(m.ram_free_mb) })} />
          <Readout label={t("memoria comprometida")} value={t("{used} de {limit}", { used: mb(m.commit_used_mb), limit: mb(m.commit_limit_mb) })} />
          <Readout label={t("archivo de paginación")} value={t(m.pagefile)} />
          {m.gpus.map(([name, vram, used]) => <Readout key={name} label={name} value={t("{total} de vídeo, {used} en uso", { total: mb(vram), used: mb(used) })} />)}
          <Readout label={t("libre en el disco de la caché")} value={mb(m.cache_free_mb)} />
        </dl>
        {v.memory_findings.length ? <FindingList items={v.memory_findings} /> : <p className="muted">{t("Cumple lo que pide VODKA.")}</p>}
        <div className="row"><Button kind="quiet" onClick={d.reload} busy={d.loading}>{t("volver a comprobar")}</Button></div>
      </section>
    </>
  );
}

/** After a VODKA game that ended on its own: every cause VODKA's logs name, with what to do. */
export function VodkaCrashDetail({ code }: { code: number | null }) {
  const d = useLoad<VodkaDiagnosis>(() => vodkaTools.diagnosis(code), [code]);
  if (d.error) return <Notice tone="error">{t(d.error)}</Notice>;
  if (!d.data) return <Skeleton rows={2} />;
  const v = d.data;
  const all = [...v.findings, ...v.memory_findings.filter((f) => f.severity !== "info")];
  return (
    <div className="stack">
      {all.length ? <FindingList items={all} /> : <p className="muted">{t("Los registros de VODKA no dicen más.")}</p>}
      {v.crash ? (
        <details className="disclosure">
          <summary>{t("registro de cierres de VODKA ({date})", { date: new Date(v.crash.unix * 1000).toLocaleString(LOCALE) })}</summary>
          <pre className="logbox" tabIndex={0}>{v.crash.text}</pre>
        </details>
      ) : null}
    </div>
  );
}
