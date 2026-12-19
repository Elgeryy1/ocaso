import { useEffect, useMemo, useState } from "react";
import { api, errText, IniOption, LogReport, ProfileKey, tuneApi } from "../api";
import { t } from "../i18n";
import { label, MAIN_GROUP, PICTURE_GROUP, PRESETS, RT_GROUP, valueLabel, VODKA_ABOUT, VODKA_CATEGORY } from "../labels";
import { Button, Field, Notice, PageHead, Segmented, Select, Skeleton } from "../ui";
import { CATEGORIES, GraphicsView, olderThan, ProfileView, VodkaDef, VodkaIssue, vodkaApi } from "../api-vodka-graphics";
import { profileNote, recommendVodkaProfile } from "../recommend";

function optionValues(o: IniOption): string[] {
  if (o.values.length > 1 || !o.range) return o.values;
  const [a, b] = o.range;
  const out = ["default"];
  for (let x = a; x <= b; x += 1) out.push(String(x));
  return out;
}

function LarpGraphics({ running }: { running: boolean }) {
  const [profile, setProfile] = useState<ProfileKey>("main");
  const [opts, setOpts] = useState<IniOption[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [draft, setDraft] = useState<Record<string, string>>({});
  const [launchOpts, setLaunchOpts] = useState<{ frame_rate: string; stream_budget: string } | null>(null);
  const [launchDraft, setLaunchDraft] = useState<{ frame_rate: string; stream_budget: string } | null>(null);
  const [log, setLog] = useState<LogReport | null>(null);
  const [saving, setSaving] = useState(false);
  const [msg, setMsg] = useState<{ tone: "ok" | "error"; text: string } | null>(null);
  const [showAll, setShowAll] = useState(false);

  const load = () => {
    setOpts(null);
    setError(null);
    api.getSettings(profile).then((o) => { setOpts(o); setDraft({}); }).catch((e) => setError(t(errText(e))));
    api.getOptions().then((o) => { setLaunchOpts(o); setLaunchDraft(o); }).catch(() => undefined);
  };
  useEffect(load, [profile]);
  useEffect(() => { api.perfReport().then(setLog).catch(() => undefined); }, []);

  // What the last session's log says this PC can do.
  const unavailable = useMemo(() => {
    const u: Record<string, Set<string>> = { upscaler: new Set(), frame_generator: new Set(), frame_generation: new Set() };
    if (!log?.found) return u;
    const cap = (n: string) => log.capabilities.find((c) => c.name === n);
    if (cap("dittosr")?.available === false) u.upscaler.add("dittosr");
    const fgNames: Record<string, string> = { dlss: "fg-dlss", fsr: "fg-fsr", mvfg: "fg-mvfg", ditto: "fg-dittosr" };
    for (const [v, n] of Object.entries(fgNames)) if (cap(n)?.available === false) u.frame_generator.add(v);
    const gen = draftValue("frame_generator");
    const c = cap(fgNames[gen] ?? "fg-dlss");
    const max = c?.detail.match(/\((\d)x\)/)?.[1];
    if (max) for (const x of ["2x", "3x", "4x", "5x", "6x"]) if (parseInt(x) > parseInt(max)) u.frame_generation.add(x);
    return u;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [log, draft, opts]);

  function draftValue(k: string) {
    return draft[k] ?? opts?.find((o) => o.key === k)?.value ?? "default";
  }
  const changed = Object.entries(draft).filter(([k, v]) => opts?.find((o) => o.key === k)?.value !== v);
  const launchChanged = !!launchOpts && !!launchDraft && (launchOpts.frame_rate !== launchDraft.frame_rate || launchOpts.stream_budget !== launchDraft.stream_budget);

  function applyPreset(values: Record<string, string>) {
    const next: Record<string, string> = { ...draft };
    for (const [k, v] of Object.entries(values)) if (opts?.some((o) => o.key === k && (o.values.includes(v) || v === "default"))) next[k] = v;
    setDraft(next);
  }

  async function save() {
    setSaving(true);
    setMsg(null);
    try {
      let n = 0;
      if (changed.length) n = await api.setSettings(profile, Object.fromEntries(changed));
      if (launchChanged && launchDraft) await api.setOptions(launchDraft.frame_rate, launchDraft.stream_budget);
      setMsg({ tone: "ok", text: launchChanged
        ? t("Guardado: {n} ajustes de LarpCity y options.ini. Hay copia del archivo anterior en enhanced\\backups\\config.", { n })
        : t("Guardado: {n} ajustes de LarpCity. Hay copia del archivo anterior en enhanced\\backups\\config.", { n }) });
      load();
    } catch (e) {
      setMsg({ tone: "error", text: t(errText(e)) });
    } finally {
      setSaving(false);
    }
  }

  const byKey = (k: string) => opts?.find((o) => o.key === k);
  const control = (o: IniOption) => (
    <Field
      key={o.key}
      label={t(label(o.key, o.title))}
      htmlFor={`s-${o.key}`}
      hint={o.section === "untested" ? t("LarpCity lo marca como sin probar en PC.") : o.takes_effect.includes("next start") ? t("Se aplica al volver a arrancar.") : undefined}
    >
      <Select
        id={`s-${o.key}`}
        value={draftValue(o.key)}
        options={optionValues(o)}
        unavailable={unavailable[o.key]}
        disabled={running}
        onChange={(v) => setDraft({ ...draft, [o.key]: v })}
      />
    </Field>
  );

  const grouped = new Set([...MAIN_GROUP, ...PICTURE_GROUP, ...RT_GROUP, "frame_rate", "language", "pipeline_cache_dir"]);
  const others = opts?.filter((o) => !grouped.has(o.key)) ?? [];

  return (
    <div className="page">
      <PageHead
        title={t("gráficos")}
        line={t("Cada opción y cada valor salen del settings.ini de tu LarpCity. Lo que tu equipo no puede usar aparece desactivado.")}
        actions={
          <Segmented
            name={t("perfil de ajustes")}
            value={profile}
            onChange={(v) => setProfile(v as ProfileKey)}
            options={[{ value: "main", label: t("historia") }, { value: "sandbox", label: t("sandbox") }]}
          />
        }
      />

      {running ? <Notice tone="warn">{t("El juego está abierto: cambia los gráficos con F10 dentro del juego. LarpCity guarda esos cambios en el mismo archivo.")}</Notice> : null}
      {error ? <Notice tone="error">{error}</Notice> : null}

      {!opts && !error ? <Skeleton rows={8} /> : null}

      {opts ? (
        <>
          <section className="presets" aria-labelledby="presets-h">
            <h2 id="presets-h">{t("perfiles")}</h2>
            <div className="presets__list">
              {PRESETS.map((p) => (
                <button key={p.id} type="button" className="preset" disabled={running} onClick={() => applyPreset(p.values)}>
                  <span className="preset__name">{t(p.name)}</span>
                  <span className="preset__line">{t(p.line)}</span>
                </button>
              ))}
            </div>
          </section>

          <section className="group" aria-labelledby="g-main">
            <h2 id="g-main">{t("escalado y frame generation")}</h2>
            <div className="grid-fields">
              {MAIN_GROUP.map(byKey).filter(Boolean).map((o) => control(o!))}
              {launchDraft ? (
                <Field label={t("Límite de fps")} htmlFor="o-fr" hint={t("options.ini manda sobre el límite del menú F10.")}>
                  <Select id="o-fr" value={launchDraft.frame_rate} options={["30", "40", "60"]} labels={(v) => t("{n} fps", { n: v })} disabled={running}
                    onChange={(v) => setLaunchDraft({ ...launchDraft, frame_rate: v })} />
                </Field>
              ) : null}
              {launchDraft ? (
                <Field label={t("Presupuesto de streaming")} htmlFor="o-sb" hint={t("Más bajo si se llena la VRAM. El juego usa 3977 MB como Series S.")}>
                  <Select id="o-sb" value={launchDraft.stream_budget} options={["default", "3500", "3000", "2500", "2000"]}
                    labels={(v) => (v === "default" ? t("el del juego") : `${v} MB`)} disabled={running}
                    onChange={(v) => setLaunchDraft({ ...launchDraft, stream_budget: v })} />
                </Field>
              ) : null}
            </div>
          </section>

          <section className="group" aria-labelledby="g-pic">
            <h2 id="g-pic">{t("imagen")}</h2>
            <div className="grid-fields">{PICTURE_GROUP.map(byKey).filter(Boolean).map((o) => control(o!))}</div>
          </section>

          <section className="group" aria-labelledby="g-rt">
            <h2 id="g-rt">{t("trazado de rayos")}</h2>
            <p className="group__line">{t("LarpCity las lee del juego pero no sabe aún qué efecto tienen en PC. Prueba de una en una.")}</p>
            <div className="grid-fields">{RT_GROUP.map(byKey).filter(Boolean).map((o) => control(o!))}</div>
          </section>

          {others.length > 0 ? <section className="group" aria-labelledby="g-all">
            <div className="group__head">
              <h2 id="g-all">{t("todas las demás")}</h2>
              <Button kind="quiet" onClick={() => setShowAll(!showAll)}>{showAll ? t("ocultar") : t("mostrar {n}", { n: others.length })}</Button>
            </div>
            {showAll ? <div className="grid-fields grid-fields--dense">{others.map(control)}</div> : null}
          </section> : null}

          <div className="savebar" role="region" aria-label={t("Guardar cambios")}>
            <p>
              {changed.length || launchChanged
                ? t("{n} cambios sin guardar: {list}", { n: changed.length + (launchChanged ? 1 : 0), list: changed.map(([k, v]) => t("{name} a {value}", { name: t(label(k)), value: t(valueLabel(v)) })).join(", ") })
                : t("Sin cambios.")}
            </p>
            {msg ? <span className={`savebar__msg savebar__msg--${msg.tone}`} role="status">{msg.text}</span> : null}
            <div className="row">
              <Button kind="quiet" onClick={() => { setDraft({}); setLaunchDraft(launchOpts); }} disabled={!changed.length && !launchChanged}>{t("descartar")}</Button>
              <Button kind="primary" onClick={save} busy={saving} disabled={running || (!changed.length && !launchChanged)}>{t("guardar")}</Button>
            </div>
          </div>
        </>
      ) : null}
    </div>
  );
}

// ---------- VODKA ----------

/** VODKA has its own page; LarpCity keeps the one above. The backend says which one is active. */
export function Graphics({ running }: { running: boolean }) {
  const [vodka, setVodka] = useState<boolean | null>(null);
  useEffect(() => {
    api.overview().then((o) => setVodka(o.port_name === "VODKA")).catch(() => setVodka(false));
  }, []);
  if (vodka === null) return <div className="page"><Skeleton rows={8} /></div>;
  return vodka ? <VodkaGraphics running={running} /> : <LarpGraphics running={running} />;
}

const PROFILE_NAMES: Record<string, string> = {
  maxfps: t("fps máximos"),
  rendimiento: t("máximo rendimiento"),
  equilibrado: t("equilibrado"),
  calidad: t("máxima calidad"),
  latencia: t("baja latencia"),
  experimental: t("experimental"),
  ps5pro: t("como PS5 Pro"),
};

/** The notes of the 0.8 profiles (the others are in recommend.ts). */
const NEW_NOTES: Record<string, string> = {
  ps5pro_vram: t("El perfil PS5 Pro presenta el juego como Series X y pide unos 12 GB de VRAM: con menos, se llenará la memoria y habrá tirones."),
  ps5pro_untested: t("Incluye los ajustes de PS5 Pro que LarpCity marca como sin probar en PC; solo se escriben los que tu settings.ini ya tiene."),
};
const note = (n: string) => NEW_NOTES[n] ?? profileNote(n);

/** What "por defecto" means for an option. */
function defaultText(d: VodkaDef, auto?: string): string {
  if (d.key === "resolution" && auto) return t("automática: {r}", { r: auto.replace("x", "×") });
  if (d.default === "") return t("el del juego");
  if (d.default === "auto") return t("según tu equipo");
  if (d.default === "launcher") return t("sigue la opción de arranque");
  return vodkaValue(d.key, d.default);
}

/** A value as the page shows it, with its unit. */
function vodkaValue(key: string, v: string): string {
  if (v === "default") return t("por defecto");
  if (key === "frame_warp_reach") return `${v.replace(".", ",")}°`;
  if (key === "first_person_fov") return `${v}°`;
  if (key === "frame_rate") return t("{n} fps", { n: v });
  if (key === "hdr_peak_brightness" || key === "hdr_paper_white") return t("{n} nits", { n: v });
  if (key === "cardBudget" || key === "keptMipsMb") return `${v} MB`;
  if (key === "dstorageCacheGb") return `${v} GB`;
  if (key === "dlssPreset") return t("preset {p}", { p: v });
  if (key === "subrenderWorkers" && v !== "auto") return t("{n} hilos", { n: v });
  if (key === "sync_interval") return t("1 de cada {n} refrescos", { n: v });
  if (/^\d+x$/.test(v)) return v.replace("x", "×");
  return t(valueLabel(v));
}

function issueTone(level: VodkaIssue["level"]): "error" | "warn" | "info" {
  return level === "error" ? "error" : level === "warn" ? "warn" : "info";
}

function VodkaGraphics({ running }: { running: boolean }) {
  const [profile, setProfile] = useState<ProfileKey>("main");
  const [view, setView] = useState<GraphicsView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [draft, setDraft] = useState<Record<string, string>>({});
  const [issues, setIssues] = useState<VodkaIssue[]>([]);
  const [saving, setSaving] = useState(false);
  const [msg, setMsg] = useState<{ tone: "ok" | "error"; text: string } | null>(null);
  const [preview, setPreview] = useState<ProfileView | null>(null);
  const [applying, setApplying] = useState(false);
  const [stream, setStream] = useState<{ frame_rate: string; stream_budget: string } | null>(null);
  const [streamDraft, setStreamDraft] = useState<string | null>(null);
  const [hdrBusy, setHdrBusy] = useState(false);
  const [hdrMsg, setHdrMsg] = useState<{ tone: "ok" | "info" | "warn"; text: string } | null>(null);

  const load = () => {
    setError(null);
    vodkaApi.graphics(profile).then((v) => { setView(v); setDraft({}); setIssues(v.issues); }).catch((e) => setError(t(errText(e))));
    api.getOptions().then((o) => { setStream(o); setStreamDraft(null); }).catch(() => undefined);
  };
  useEffect(() => { setView(null); load(); }, [profile]); // eslint-disable-line react-hooks/exhaustive-deps

  const current = (d: VodkaDef) => (d.store === "ini" ? view?.ini[d.key] : view?.launch[d.key]) ?? "default";
  const value = (d: VodkaDef) => draft[d.key] ?? current(d);
  const changed = view ? view.defs.filter((d) => draft[d.key] !== undefined && draft[d.key] !== current(d)) : [];
  const streamChanged = !!stream && streamDraft !== null && streamDraft !== stream.stream_budget;

  // The checks follow the unsaved values.
  useEffect(() => {
    if (!view) return;
    const values: Record<string, string> = { ...view.ini };
    for (const d of view.defs) if (d.store === "ini" && draft[d.key] !== undefined) values[d.key] = draft[d.key];
    // An answer for older values that arrives late is dropped.
    let live = true;
    const id = window.setTimeout(() => { vodkaApi.check(values).then((r) => { if (live) setIssues(r); }).catch(() => undefined); }, 150);
    return () => { live = false; window.clearTimeout(id); };
  }, [draft, view]);

  const changedKeys = new Set(changed.map((d) => d.key));
  const blocking = issues.filter((i) => i.level === "error" && i.keys.some((k) => changedKeys.has(k)) && !view?.issues.some((o) => o.code === i.code));

  function setValue(key: string, v: string) {
    setDraft((d) => ({ ...d, [key]: v }));
    setMsg(null);
  }
  function restoreCategory(cat: string) {
    if (!view) return;
    const next = { ...draft };
    for (const d of view.defs) if (d.category === cat) next[d.key] = "default";
    setDraft(next);
  }

  async function save() {
    if (!view) return;
    setSaving(true);
    setMsg(null);
    try {
      const ini = Object.fromEntries(changed.filter((d) => d.store === "ini").map((d) => [d.key, draft[d.key]]));
      const launch = Object.fromEntries(changed.filter((d) => d.store === "launch").map((d) => [d.key, draft[d.key]]));
      let n = 0;
      if (Object.keys(ini).length) n += await api.setSettings(profile, ini);
      if (Object.keys(launch).length) n += await vodkaApi.setLaunch(launch);
      if (streamChanged && stream && streamDraft !== null) { await api.setOptions(stream.frame_rate, streamDraft); n += 1; }
      setMsg({ tone: "ok", text: t("Guardado: {n} ajustes de VODKA. Hay copia del archivo anterior en enhanced\\backups.", { n }) });
      load();
    } catch (e) {
      setMsg({ tone: "error", text: t(errText(e)) });
    } finally {
      setSaving(false);
    }
  }

  async function applyProfile(p: ProfileView) {
    setApplying(true);
    setMsg(null);
    try {
      const n = await vodkaApi.applyProfile(profile, p.plan.id);
      if (view && view.console !== p.plan.console) await api.setConfig({ console: p.plan.console });
      setMsg({ tone: "ok", text: t("Perfil {name} aplicado: {n} cambios.", { name: PROFILE_NAMES[p.plan.id] ?? p.plan.id, n: n + (view && view.console !== p.plan.console ? 1 : 0) }) });
      setPreview(null);
      load();
    } catch (e) {
      setMsg({ tone: "error", text: t(errText(e)) });
    } finally {
      setApplying(false);
    }
  }

  /** The HDR values for the screen Windows has HDR on, as unsaved changes. */
  async function suggestHdr() {
    if (!view) return;
    setHdrBusy(true);
    setHdrMsg(null);
    try {
      const h = await tuneApi.hdrSuggest();
      const lit = h.displays.find((d) => d.hdr);
      if (!lit) {
        setHdrMsg({ tone: "info", text: t("Windows no tiene el HDR activado en ninguna pantalla. Actívalo en Configuración > Pantalla y vuelve a probar.") });
      } else if (!h.suggestion.length) {
        setHdrMsg({ tone: "warn", text: t("Tu pantalla dice que llega a {n} nits: es poco para HDR y se verá mejor sin él.", { n: Math.round(lit.max_nits) }) });
      } else {
        const next = { ...draft };
        for (const [k, v] of h.suggestion) {
          const d = defByKey(k);
          if (d && !tooNew(d, v)) next[k] = v;
        }
        setDraft(next);
        setMsg(null);
        setHdrMsg({ tone: "ok", text: t("Propuesta para tu pantalla ({n} nits según Windows). Revisa los valores y guarda.", { n: Math.round(lit.max_nits) }) });
      }
    } catch (e) {
      setHdrMsg({ tone: "warn", text: t(errText(e)) });
    } finally {
      setHdrBusy(false);
    }
  }

  const m = view?.machine;
  const suggested = m ? recommendVodkaProfile(m) : null;
  const defByKey = (k: string) => view?.defs.find((d) => d.key === k);
  /** The release a value needs when the installed VODKA is older ("" when it has it). */
  const needs = (d: VodkaDef, v: string) => {
    const want = d.value_since?.find(([x]) => x === v)?.[1] ?? (v !== "default" ? d.since : "");
    return want && olderThan(view?.version, want) ? want : "";
  };
  const tooNew = (d: VodkaDef, v: string) => needs(d, v) !== "";

  const control = (d: VodkaDef) => {
    const v = value(d);
    const missing = d.since && olderThan(view?.version, d.since) ? d.since : "";
    const later = new Set(d.values.filter((x) => tooNew(d, x)));
    const hint = (
      <>
        {missing ? <>{t("Llega con VODKA {v}: actualízalo en «actualizar» para usarlo.", { v: missing.replace(/^v/, "") })}{" "}</> : null}
        {t(VODKA_ABOUT[d.key] ?? "")}{" "}
        <span className="muted">
          {t("Por defecto: {v}.", { v: defaultText(d, view?.auto_resolution) })}
          {d.store === "launch" || d.when === "start" ? " " + t("Se aplica al volver a arrancar.") : ""}
          {later.size && !missing ? " " + t("{list}: con VODKA {v} o más nuevo.", { list: [...later].map((x) => vodkaValue(d.key, x)).join(", "), v: needs(d, [...later][0]).replace(/^v/, "") }) : ""}
        </span>
      </>
    );
    return (
      <div key={d.key}>
        <Field label={t(label(d.key)) + (d.experimental ? " · " + t("experimental") : "")} htmlFor={`v-${d.key}`} hint={hint}>
          <Select id={`v-${d.key}`} value={v} options={["default", ...d.values]} labels={(x) => vodkaValue(d.key, x)} unavailable={later}
            disabled={(running && d.store === "ini") || (!!missing && v === "default")}
            onChange={(x) => setValue(d.key, x)} />
        </Field>
        {v !== "default" ? <Button kind="quiet" onClick={() => setValue(d.key, "default")} disabled={running && d.store === "ini"}>{t("restaurar")}</Button> : null}
      </div>
    );
  };

  return (
    <div className="page">
      <PageHead
        title={t("gráficos")}
        line={t("Los ajustes de VODKA {v}, con sus valores reales. Ocaso comprueba las combinaciones que VODKA no admite antes de guardar.", { v: (view?.known ?? "v0.8.1").replace(/^v/, "") })}
        actions={
          <Segmented name={t("perfil de ajustes")} value={profile} onChange={(v) => setProfile(v as ProfileKey)}
            options={[{ value: "main", label: t("historia") }, { value: "sandbox", label: t("sandbox") }]} />
        }
      />

      {running ? <Notice tone="warn">{t("El juego está abierto: cambia los gráficos con F10 dentro del juego. Las opciones de arranque sí se pueden guardar: se aplican la próxima vez.")}</Notice> : null}
      {error ? <Notice tone="error">{error}</Notice> : null}
      {!view && !error ? <Skeleton rows={8} /> : null}

      {view && m ? (
        <>
          <p className="muted">
            {m.card.name || t("gráfica sin identificar")}
            {m.card.vram_mb ? " · " + t("{gb} GB de VRAM", { gb: (m.card.vram_mb / 1024).toFixed(0) }) : ""}
            {m.card.driver_text ? " · " + t("driver {d}", { d: m.card.driver_text }) : ""}
            {" · "}{m.width}×{m.height}
            {m.ram_mb ? " · " + t("{gb} GB de RAM", { gb: Math.round(m.ram_mb / 1024) }) : ""}
            {m.threads ? " · " + t("{n} hilos", { n: m.threads }) : ""}
            {view.version ? " · VODKA " + view.version.replace(/^v/, "") : ""}
          </p>
          {view.version && view.known && olderThan(view.version, view.known)
            ? <Notice tone="info">{t("Tienes VODKA {v}. Las opciones que llegaron después salen desactivadas: actualízalo en «actualizar» para usarlas.", { v: view.version.replace(/^v/, "") })}</Notice>
            : null}
          {view.ini_error ? <Notice tone="warn">{t(view.ini_error)}</Notice> : null}

          {view.needs.some((n) => !n.ready) ? (
            <Notice tone="warn">
              {t("Tus ajustes usan componentes que faltan o no coinciden con su SHA-256: {list}. Instálalos en «componentes».", { list: view.needs.filter((n) => !n.ready).map((n) => n.title).join(", ") })}{" "}
              <a href="#runtimes">{t("ir a componentes")}</a>
            </Notice>
          ) : null}

          {issues.length ? (
            <section className="group" aria-labelledby="v-issues">
              <h2 id="v-issues">{t("avisos")}</h2>
              {issues.map((i) => <Notice key={i.code} tone={issueTone(i.level)}>{t(i.text)}</Notice>)}
            </section>
          ) : null}

          {view.warp ? (
            <Notice tone={view.warp.state === "running" ? "ok" : view.warp.state === "seen" ? "info" : "warn"}>
              {view.warp.state === "running" ? t("En la última partida, Frame Warp arrancó (NGX de Reflex 2 creado).")
                : view.warp.state === "failed" ? t("En la última partida, Frame Warp falló al arrancar. Mira el registro en «diagnóstico».")
                : view.warp.state === "no_dll" ? t("En la última partida, VODKA no encontró nvngx_latewarp.dll.")
                : t("El registro de la última partida menciona Frame Warp.")}
            </Notice>
          ) : null}

          <section className="presets" aria-labelledby="v-presets">
            <h2 id="v-presets">{t("perfiles para tu equipo")}</h2>
            <p className="group__line">{t("Calculados con tu gráfica, su memoria, tu CPU, tu RAM y la resolución. Antes de aplicar uno ves qué cambia.")}</p>
            <div className="presets__list">
              {view.profiles.map((p) => (
                <button key={p.plan.id} type="button" className="preset" disabled={running} aria-pressed={preview?.plan.id === p.plan.id} onClick={() => setPreview(p)}>
                  <span className="preset__name">{PROFILE_NAMES[p.plan.id] ?? p.plan.id}{suggested?.id === p.plan.id ? " · " + t("recomendado") : ""}</span>
                  <span className="preset__line">{p.changes.length ? t("{n} cambios", { n: p.changes.length }) : t("ya lo tienes")}</span>
                </button>
              ))}
            </div>
            {suggested ? <p className="muted">{t(suggested.reason)}</p> : null}
            {preview ? (
              <div className="card">
                <h3 className="card__title">{t("Qué cambia con {name}", { name: PROFILE_NAMES[preview.plan.id] ?? preview.plan.id })}</h3>
                {preview.error ? <Notice tone="error">{t(preview.error)}</Notice> : null}
                {preview.plan.notes.map((n) => <p key={n} className="card__line">{note(n)}</p>)}
                {preview.changes.length ? (
                  <div className="table-scroll">
                    <table className="table">
                      <thead><tr><th scope="col">{t("ajuste")}</th><th scope="col">{t("ahora")}</th><th scope="col">{t("pasa a")}</th></tr></thead>
                      <tbody>
                        {preview.changes.map((c) => (
                          <tr key={c.key}>
                            <th scope="row">{c.key === "console" ? t("Consola que se presenta al juego") : t(label(c.key))}{defByKey(c.key)?.store === "launch" ? <span className="muted"> · {t("al arrancar")}</span> : null}</th>
                            <td>{c.key === "console" ? (c.from === "x" ? "Series X" : "Series S") : vodkaValue(c.key, c.from)}</td>
                            <td>{c.key === "console" ? (c.to === "x" ? "Series X" : "Series S") : vodkaValue(c.key, c.to)}</td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                ) : <p className="card__line">{t("Ya tienes estos valores.")}</p>}
                <div className="card__actions row">
                  <Button kind="quiet" onClick={() => setPreview(null)}>{t("cancelar")}</Button>
                  <Button kind="primary" onClick={() => applyProfile(preview)} busy={applying} disabled={running || !!preview.error || !preview.changes.length || changed.length > 0}>{t("aplicar")}</Button>
                </div>
                {changed.length > 0 ? <p className="muted">{t("Guarda o descarta tus cambios antes de aplicar un perfil.")}</p> : null}
              </div>
            ) : null}
          </section>

          {CATEGORIES.map((cat) => {
            const defs = view.defs.filter((d) => d.category === cat);
            if (!defs.length) return null;
            return (
              <section key={cat} className="group" aria-labelledby={`v-${cat}`}>
                <div className="group__head">
                  <h2 id={`v-${cat}`}>{t(VODKA_CATEGORY[cat])}</h2>
                  <Button kind="quiet" onClick={() => restoreCategory(cat)} disabled={running || defs.every((d) => value(d) === "default")}>{t("restaurar valores por defecto")}</Button>
                </div>
                {cat === "experimental" ? <p className="group__line">{t("Todo lo de aquí viene apagado, como en VODKA. Actívalo de uno en uno y prueba.")}</p> : null}
                {cat === "frame_gen" ? <p className="group__line">{t("Los fps generados no hacen que el juego responda antes: cuenta los renderizados.")}</p> : null}
                {cat === "pantalla" && defs.some((d) => d.key === "hdr_peak_brightness") ? (
                  <div className="row">
                    <Button kind="secondary" onClick={suggestHdr} busy={hdrBusy} disabled={running || hdrBusy || !!(defByKey("hdr_peak_brightness")?.since && olderThan(view.version, defByKey("hdr_peak_brightness")?.since))}>{t("ajustar HDR a mi pantalla")}</Button>
                  </div>
                ) : null}
                {cat === "pantalla" && hdrMsg ? <Notice tone={hdrMsg.tone}>{hdrMsg.text}</Notice> : null}
                <div className="grid-fields">
                  {defs.map(control)}
                  {cat === "memoria" && stream ? (
                    <Field label={t("Presupuesto de streaming")} htmlFor="v-sb" hint={t("Más bajo si se llena la VRAM. Va en options.ini, al arrancar.")}>
                      <Select id="v-sb" value={streamDraft ?? stream.stream_budget} options={["default", "3500", "3000", "2500", "2000"]}
                        labels={(v) => (v === "default" ? t("el del juego") : `${v} MB`)} onChange={(v) => setStreamDraft(v)} />
                    </Field>
                  ) : null}
                </div>
              </section>
            );
          })}

          <div className="savebar" role="region" aria-label={t("Guardar cambios")}>
            <p>
              {changed.length || streamChanged
                ? t("{n} cambios sin guardar: {list}", { n: changed.length + (streamChanged ? 1 : 0), list: changed.map((d) => t("{name} a {value}", { name: t(label(d.key)), value: vodkaValue(d.key, draft[d.key]) })).join(", ") })
                : t("Sin cambios.")}
            </p>
            {blocking.length ? <span className="savebar__msg savebar__msg--error" role="status">{t("No se puede guardar: {why}", { why: blocking.map((i) => t(i.text)).join(" ") })}</span> : null}
            {msg ? <span className={`savebar__msg savebar__msg--${msg.tone}`} role="status">{msg.text}</span> : null}
            <div className="row">
              <Button kind="quiet" onClick={() => { setDraft({}); setStreamDraft(null); }} disabled={!changed.length && !streamChanged}>{t("descartar")}</Button>
              <Button kind="primary" onClick={save} busy={saving} disabled={(running && changed.some((d) => d.store === "ini")) || blocking.length > 0 || (!changed.length && !streamChanged)}>{t("guardar")}</Button>
            </div>
          </div>
        </>
      ) : null}
    </div>
  );
}
