import { useEffect, useMemo, useState } from "react";
import { api, errText } from "../api";
import { CONTROL_GROUPS, keyFromEvent, keyFromMouse, keyName, SAFE_KEYS } from "../labels";
import { Button, Field, Notice, PageHead, Select, Skeleton } from "../ui";

type Map = Record<string, string>;
const split = (v: string | undefined) => (!v || v === "none" ? [] : v.split(",").map((s) => s.trim()).filter(Boolean));

const EXTRAS: { key: string; label: string; options: string[]; labels: Record<string, string>; hint: string; def?: string }[] = [
  { key: "sensitivity", label: "Sensibilidad del ratón", options: ["0.5", "0.75", "1.0", "1.25", "1.5", "2.0"], labels: {}, hint: "1.0 es la de LarpCity.", def: "1.0" },
  { key: "ads_sensitivity", label: "Sensibilidad al apuntar", options: ["0.5", "0.75", "1.0", "1.25", "1.5"], labels: {}, hint: "Multiplica la sensibilidad con el arma en alto.", def: "1.0" },
  { key: "invert_y", label: "Invertir eje vertical", options: ["0", "1"], labels: { "0": "no", "1": "sí" }, hint: "" },
  { key: "wheel_invert", label: "Invertir la rueda", options: ["0", "1"], labels: { "0": "no", "1": "sí" }, hint: "" },
  { key: "lmb_melee", label: "Clic izquierdo pega sin arma", options: ["0", "1"], labels: { "0": "no", "1": "sí" }, hint: "Pegar sin arma con el ratón." },
  { key: "keyboard_driving", label: "Conducir con el teclado", options: ["0", "1"], labels: { "0": "no", "1": "sí" }, hint: "W y S aceleran y frenan; se aplica al reiniciar.", def: "1" },
  { key: "vehicle_auto_center", label: "Cámara del coche se recentra", options: ["auto", "0", "1"], labels: { auto: "automático", "0": "no", "1": "sí" }, hint: "F8 lo cambia en el juego.", def: "1" },
  { key: "flight_mouse", label: "Volar con el ratón", options: ["0", "1"], labels: { "0": "no", "1": "sí" }, hint: "El ratón inclina el avión en vez de mover la cámara." },
];

export function Controls({ running }: { running: boolean }) {
  const [saved, setSaved] = useState<Map | null>(null);
  const [draft, setDraft] = useState<Map>({});
  const [error, setError] = useState<string | null>(null);
  const [capture, setCapture] = useState<{ key: string; add: boolean } | null>(null);
  const [captureNote, setCaptureNote] = useState<string | null>(null);
  const [msg, setMsg] = useState<{ tone: "ok" | "error"; text: string } | null>(null);
  const [saving, setSaving] = useState(false);

  const load = () => api.getControls().then((pairs) => { setSaved(Object.fromEntries(pairs)); setDraft({}); }).catch((e) => setError(errText(e)));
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
      else setCaptureNote("Esa tecla no está en la lista que LarpCity lee con seguridad. Asígnala desde F10, controles, dentro del juego.");
    };
    const onMouse = (e: MouseEvent) => {
      const k = keyFromMouse(e.button);
      if (k) { e.preventDefault(); put(k); }
    };
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("mousedown", onMouse, true);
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
      setMsg({ tone: "ok", text: `Guardado en controls.ini (${changes.length} cambios). La versión anterior está en enhanced\\backups\\config.${running ? " El juego la lee al volver a arrancar o desde F10." : ""}` });
      load();
    } catch (e) {
      setMsg({ tone: "error", text: errText(e) });
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="page">
      <PageHead
        title="controles"
        line="Tu controls.ini, con el nombre de lo que hace cada tecla. Solo se escriben las acciones que cambies."
      />
      {error ? <Notice tone="error">{error}</Notice> : null}
      {!saved && !error ? <Skeleton rows={10} /> : null}

      {saved ? (
        <>
          {capture ? (
            <Notice tone="info">
              Pulsa la tecla o el botón del ratón para «{CONTROL_GROUPS.flatMap((g) => g.actions).find((a) => a.key === capture.key)?.name}». Esc cancela, Supr la deja sin tecla.
              {captureNote ? <><br />{captureNote}</> : null}
            </Notice>
          ) : null}

          <div className="controls">
            {CONTROL_GROUPS.map((g) => (
              <section key={g.name} className="group" aria-labelledby={`cg-${g.name}`}>
                <h2 id={`cg-${g.name}`}>{g.name}</h2>
                <table className="table table--controls">
                  <colgroup><col style={{ width: "40%" }} /><col style={{ width: "30%" }} /><col style={{ width: "30%" }} /></colgroup>
                  <thead>
                    <tr><th scope="col">Acción</th><th scope="col">Teclas</th><th scope="col"><span className="visually-hidden">Cambiar</span></th></tr>
                  </thead>
                  <tbody>
                    {g.actions.map((a) => {
                      const keys = split(value(a.key));
                      const dirty = a.key in draft && draft[a.key] !== (saved[a.key] ?? "none");
                      return (
                        <tr key={a.key} className={capture?.key === a.key ? "is-capturing" : undefined}>
                          <th scope="row">
                            <span className="action__name">{a.name}</span>
                            {a.hint ? <span className="action__hint">{a.hint}</span> : null}
                          </th>
                          <td>
                            <span className="keys">
                              {keys.length ? keys.map((k) => <kbd key={k}>{keyName(k)}</kbd>) : <span className="muted">sin tecla</span>}
                              {dirty ? <span className="dirty">sin guardar</span> : null}
                            </span>
                          </td>
                          <td className="cell-actions">
                            <Button kind="quiet" onClick={() => setCapture({ key: a.key, add: false })}>cambiar</Button>
                            <Button kind="quiet" onClick={() => setCapture({ key: a.key, add: true })}>añadir</Button>
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </section>
            ))}

            <section className="group" aria-labelledby="cg-raton">
              <h2 id="cg-raton">ratón y conducción</h2>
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
                Sin teclado numérico, los aviones también van con I, J, K y L. Tu tecla Copilot (Insert) se asigna desde F10, controles, en el juego: Ocaso solo escribe nombres de tecla que LarpCity seguro que entiende.
              </p>
            </section>
          </div>

          {conflicts.length ? (
            <Notice tone="warn">Teclas repetidas a pie: {conflicts.map(([k, v]) => `${keyName(k)} (${v.join(" y ")})`).join("; ")}.</Notice>
          ) : null}

          <div className="savebar" role="region" aria-label="Guardar controles">
            <p>{changes.length ? `${changes.length} cambios sin guardar.` : "Sin cambios."}</p>
            {msg ? <span className={`savebar__msg savebar__msg--${msg.tone}`} role="status">{msg.text}</span> : null}
            <div className="row">
              <Button kind="quiet" onClick={() => setDraft({})} disabled={!changes.length}>descartar</Button>
              <Button kind="primary" onClick={save} busy={saving} disabled={!changes.length}>guardar</Button>
            </div>
          </div>
        </>
      ) : null}
    </div>
  );
}
