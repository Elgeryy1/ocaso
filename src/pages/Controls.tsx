import { Fragment, useEffect, useMemo, useState } from "react";
import { api, errText } from "../api";
import { t } from "../i18n";
import { CONTROL_GROUPS, keyFromEvent, keyFromMouse, keyName, SAFE_KEYS } from "../labels";
import { Button, Field, Notice, PageHead, Select, Skeleton } from "../ui";

type Map = Record<string, string>;
const split = (v: string | undefined) => (!v || v === "none" ? [] : v.split(",").map((s) => s.trim()).filter(Boolean));

const EXTRAS: { key: string; label: string; options: string[]; labels: Record<string, string>; hint: string; def?: string }[] = [
  { key: "sensitivity", label: t("Sensibilidad del ratón"), options: ["0.5", "0.75", "1.0", "1.25", "1.5", "2.0"], labels: {}, hint: t("1.0 es la de LarpCity."), def: "1.0" },
  { key: "ads_sensitivity", label: t("Sensibilidad al apuntar"), options: ["0.5", "0.75", "1.0", "1.25", "1.5"], labels: {}, hint: t("Multiplica la sensibilidad con el arma en alto."), def: "1.0" },
  { key: "invert_y", label: t("Invertir eje vertical"), options: ["0", "1"], labels: { "0": t("no"), "1": t("sí") }, hint: "" },
  { key: "wheel_invert", label: t("Invertir la rueda"), options: ["0", "1"], labels: { "0": t("no"), "1": t("sí") }, hint: "" },
  { key: "lmb_melee", label: t("Clic izquierdo pega sin arma"), options: ["0", "1"], labels: { "0": t("no"), "1": t("sí") }, hint: t("Pegar sin arma con el ratón.") },
  { key: "keyboard_driving", label: t("Conducir con el teclado"), options: ["0", "1"], labels: { "0": t("no"), "1": t("sí") }, hint: t("W y S aceleran y frenan; se aplica al reiniciar."), def: "1" },
  { key: "vehicle_auto_center", label: t("Cámara del coche se recentra"), options: ["auto", "0", "1"], labels: { auto: t("automático"), "0": t("no"), "1": t("sí") }, hint: t("F8 lo cambia en el juego."), def: "1" },
  { key: "flight_mouse", label: t("Volar con el ratón"), options: ["0", "1"], labels: { "0": t("no"), "1": t("sí") }, hint: t("El ratón inclina el avión en vez de mover la cámara.") },
];

export function Controls({ running }: { running: boolean }) {
  const [saved, setSaved] = useState<Map | null>(null);
  const [draft, setDraft] = useState<Map>({});
  const [error, setError] = useState<string | null>(null);
  const [capture, setCapture] = useState<{ key: string; add: boolean } | null>(null);
  const [captureNote, setCaptureNote] = useState<string | null>(null);
  const [msg, setMsg] = useState<{ tone: "ok" | "error"; text: string } | null>(null);
  const [saving, setSaving] = useState(false);

  const load = () => api.getControls().then((pairs) => { setSaved(Object.fromEntries(pairs)); setDraft({}); }).catch((e) => setError(t(errText(e))));
  useEffect(() => { load(); }, []);

  const value = (k: string) => draft[k] ?? saved?.[k] ?? "none";

  useEffect(() => {
    if (!capture) return;
    const put = (name: string) => {
      const cur = split(value(capture.key));
      const next = capture.add ? Array.from(new Set([...cur, name])) : [name];
      setDraft((d) => ({ ...d, [capture.key]: next.join(", ") }));
      setCapture(null);
      setCaptureNote(null);
    };
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.code === "Escape") { setCapture(null); setCaptureNote(null); return; }
      if (e.code === "Delete") { setDraft((d) => ({ ...d, [capture.key]: "none" })); setCapture(null); return; }
      const k = keyFromEvent(e);
      if (k && SAFE_KEYS.has(k)) put(k);
      else setCaptureNote(t("Esa tecla no está en la lista que LarpCity lee con seguridad. Asígnala desde F10, controles, dentro del juego."));
    };
    const onMouse = (e: MouseEvent) => {
      // The row's own "cancel" button is a click, not a key to assign.
      if (e.target instanceof Element && e.target.closest("[data-capture-cancel]")) return;
      const k = keyFromMouse(e.button);
      if (k) { e.preventDefault(); put(k); }
    };
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("mousedown", onMouse, true);
    // The instructions are under the row: bring them into view (clear of the save bar), and give the pad its way out.
    const row = document.getElementById("capture-row");
    row?.scrollIntoView({ block: "center" });
    if (document.documentElement.classList.contains("pad-active")) row?.querySelector<HTMLButtonElement>("button")?.focus({ preventScroll: true });
    return () => { window.removeEventListener("keydown", onKey, true); window.removeEventListener("mousedown", onMouse, true); };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [capture]);

  const conflicts = useMemo(() => {
    const seen: Record<string, string[]> = {};
    for (const g of CONTROL_GROUPS.filter((g) => g.name === "a pie" || g.name === "menús y cámara")) {
      for (const a of g.actions) for (const k of split(value(a.key))) (seen[k] ??= []).push(a.name);
    }
    return Object.entries(seen).filter(([, v]) => v.length > 1);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [draft, saved]);

  const changes = Object.entries(draft).filter(([k, v]) => (saved?.[k] ?? "none") !== v);

  async function save() {
    setSaving(true);
    setMsg(null);
    try {
      await api.setControls(Object.fromEntries(changes));
      setMsg({ tone: "ok", text: t("Guardado en controls.ini ({n} cambios). La versión anterior está en enhanced\\backups\\config.", { n: changes.length }) + (running ? " " + t("El juego la lee al volver a arrancar o desde F10.") : "") });
      load();
    } catch (e) {
      setMsg({ tone: "error", text: t(errText(e)) });
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="page">
      <PageHead
        title={t("controles")}
        line={t("Tu controls.ini, con el nombre de lo que hace cada tecla. Solo se escriben las acciones que cambies.")}
      />
      {error ? <Notice tone="error">{error}</Notice> : null}
      {!saved && !error ? <Skeleton rows={10} /> : null}

      {saved ? (
        <>
          <div className="controls">
            {CONTROL_GROUPS.map((g) => (
              <section key={g.name} className="group" aria-labelledby={`cg-${g.name}`}>
                <h2 id={`cg-${g.name}`}>{t(g.name)}</h2>
                <table className="table table--controls">
                  <colgroup><col style={{ width: "40%" }} /><col style={{ width: "30%" }} /><col style={{ width: "30%" }} /></colgroup>
                  <thead>
                    <tr><th scope="col">{t("Acción")}</th><th scope="col">{t("Teclas")}</th><th scope="col"><span className="visually-hidden">{t("Cambiar")}</span></th></tr>
                  </thead>
                  <tbody>
                    {g.actions.map((a) => {
                      const keys = split(value(a.key));
                      const dirty = a.key in draft && draft[a.key] !== (saved[a.key] ?? "none");
                      return (
                        <Fragment key={a.key}>
                        <tr className={capture?.key === a.key ? "is-capturing" : undefined}>
                          <th scope="row">
                            <span className="action__name">{t(a.name)}</span>
                            {a.hint ? <span className="action__hint">{t(a.hint)}</span> : null}
                          </th>
                          <td>
                            <span className="keys">
                              {keys.length ? keys.map((k) => <kbd key={k}>{t(keyName(k))}</kbd>) : <span className="muted">{t("sin tecla")}</span>}
                              {dirty ? <span className="dirty">{t("sin guardar")}</span> : null}
                            </span>
                          </td>
                          <td className="cell-actions">
                            <Button kind="quiet" onClick={() => setCapture({ key: a.key, add: false })}>{t("cambiar")}</Button>
                            <Button kind="quiet" onClick={() => setCapture({ key: a.key, add: true })}>{t("añadir")}</Button>
                          </td>
                        </tr>
                        {capture?.key === a.key ? (
                          <tr className="subrow is-capturing" id="capture-row">
                            <td colSpan={3}>
                              <div className="row">
                                <p role="status">
                                  {t("Pulsa la tecla o el botón del ratón para «{name}». Esc cancela, Supr la deja sin tecla.", { name: t(a.name) })}
                                  {captureNote ? <><br />{captureNote}</> : null}
                                </p>
                                <button type="button" className="btn btn--quiet" data-capture-cancel onClick={() => { setCapture(null); setCaptureNote(null); }}><span>{t("cancelar")}</span></button>
                              </div>
                            </td>
                          </tr>
                        ) : null}
                        </Fragment>
                      );
                    })}
                  </tbody>
                </table>
              </section>
            ))}

            <section className="group" aria-labelledby="cg-raton">
              <h2 id="cg-raton">{t("ratón y conducción")}</h2>
              <div className="grid-fields">
                {EXTRAS.map((x) => (
                  <Field key={x.key} label={x.label} htmlFor={`x-${x.key}`} hint={x.hint || undefined}>
                    <Select id={`x-${x.key}`} value={draft[x.key] ?? saved[x.key] ?? x.def ?? "0"}
                      options={x.options} labels={(v) => x.labels[v] ?? v}
                      onChange={(v) => setDraft({ ...draft, [x.key]: v })} />
                  </Field>
                ))}
              </div>
              <p className="group__line">
                {t("Sin teclado numérico, los aviones también van con I, J, K y L. Tu tecla Copilot (Insert) se asigna desde F10, controles, en el juego: Ocaso solo escribe nombres de tecla que LarpCity seguro que entiende.")}
              </p>
            </section>
          </div>

          {conflicts.length ? (
            <Notice tone="warn">{t("Teclas repetidas a pie: {list}.", { list: conflicts.map(([k, v]) => `${t(keyName(k))} (${v.map((n) => t(n)).join(t(" y "))})`).join("; ") })}</Notice>
          ) : null}

          <div className="savebar" role="region" aria-label={t("Guardar controles")}>
            <p>{changes.length ? t("{n} cambios sin guardar.", { n: changes.length }) : t("Sin cambios.")}</p>
            {msg ? <span className={`savebar__msg savebar__msg--${msg.tone}`} role="status">{msg.text}</span> : null}
            <div className="row">
              <Button kind="quiet" onClick={() => setDraft({})} disabled={!changes.length}>{t("descartar")}</Button>
              <Button kind="primary" onClick={save} busy={saving} disabled={!changes.length}>{t("guardar")}</Button>
            </div>
          </div>
        </>
      ) : null}
    </div>
  );
}
