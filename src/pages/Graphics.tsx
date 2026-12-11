import { useEffect, useMemo, useState } from "react";
import { api, errText, IniOption, LogReport, ProfileKey } from "../api";
import { t } from "../i18n";
import { label, MAIN_GROUP, PICTURE_GROUP, PRESETS, RT_GROUP, valueLabel } from "../labels";
import { Button, Field, Notice, PageHead, Segmented, Select, Skeleton } from "../ui";

function optionValues(o: IniOption): string[] {
  if (o.values.length > 1 || !o.range) return o.values;
  const [a, b] = o.range;
  const out = ["default"];
  for (let x = a; x <= b; x += 1) out.push(String(x));
  return out;
}

export function Graphics({ running }: { running: boolean }) {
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
            options={[{ value: "main", label: t("historia") }, { value: "sandbox", label: t("sandbox") }, { value: "coop", label: t("co-op") }]}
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
