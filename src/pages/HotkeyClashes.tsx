import { useState } from "react";
import { ask } from "../confirm";
import { errText, HotkeyReport, hotkeysApi } from "../api";
import { t } from "../i18n";
import { Button, Field, Notice, Skeleton, useLoad } from "../ui";

// The keys of the active port and of the mods installed from the store, and the ones two of them
// share (a warning, never a block). SumoNoir Achievements' list key can be changed here: Ocaso
// edits its config.ini in every profile, with a copy of the file first.

export default function HotkeyClashes() {
  const report = useLoad<HotkeyReport>(() => hotkeysApi.report(), []);
  const [key, setKey] = useState("");
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<{ tone: "ok" | "error"; text: string } | null>(null);
  const r = report.data;
  const a = r?.achievements ?? null;

  async function change(to: string) {
    if (!a || !to.trim()) return;
    const yes = await ask(
      t("Ocaso cambia «key» en el config.ini de SumoNoir Achievements de cada perfil ({n} archivos) y guarda antes una copia de cada uno. Hazlo con el juego cerrado.", { n: a.files.length }),
      { title: t("¿Abrir la lista de logros con {key}?", { key: to.trim() }), okLabel: t("cambiar tecla") },
    );
    if (!yes) return;
    setBusy(true);
    setMsg(null);
    try {
      setMsg({ tone: "ok", text: t(await hotkeysApi.setModKey(a.id, to.trim())) });
      setKey("");
      report.reload();
    } catch (e) {
      setMsg({ tone: "error", text: t(errText(e)) });
    } finally {
      setBusy(false);
    }
  }

  const withKeys = r?.mods.filter((m) => m.keys.length > 0) ?? [];

  return (
    <section className="group" aria-labelledby="hk-title">
      <div className="group__head">
        <h2 id="hk-title">{t("teclas de los mods")}</h2>
        <Button kind="quiet" onClick={() => report.reload()} busy={report.loading && !!r}>{t("actualizar")}</Button>
      </div>
      {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}
      {report.error ? <Notice tone="error">{t(report.error)}</Notice> : null}
      {report.loading && !r ? <Skeleton rows={3} /> : null}
      {r ? (
        <>
          {r.clashes.length === 0 ? (
            <p className="muted">{withKeys.length ? t("Ninguna tecla repetida entre {port} y tus mods.", { port: r.port_name }) : t("Tus mods de la tienda no usan teclas que Ocaso conozca.")}</p>
          ) : (
            <Notice tone="warn">
              {t("Al pulsar estas teclas en la partida pasan dos cosas a la vez:")}
              <ul>
                {r.clashes.map((c, i) => (
                  <li key={i}>
                    {c.port
                      ? t("{key}: {name} y {port} ({what})", { key: c.key, name: c.name, port: c.with, what: t(c.what) })
                      : t("{key}: {name} y {other}", { key: c.key, name: c.name, other: c.with })}
                  </li>
                ))}
              </ul>
            </Notice>
          )}

          <details className="disclosure">
            <summary>{t("todas las teclas")}</summary>
            <table className="table">
              <thead><tr><th scope="col">{t("Tecla")}</th><th scope="col">{t("Qué hace")}</th></tr></thead>
              <tbody>
                {r.port_keys.map(([k, what]) => (
                  <tr key={"p" + k}><th scope="row">{k}</th><td>{r.port_name}: {t(what)}</td></tr>
                ))}
                {withKeys.flatMap((m) => m.keys.map((k) => (
                  <tr key={m.id + k}><th scope="row">{k}</th><td>{m.name}</td></tr>
                )))}
              </tbody>
            </table>
          </details>

          {a ? (
            <form className="inline-form" onSubmit={(e) => { e.preventDefault(); change(key || a.suggested); }}>
              <Field label={t("Tecla de la lista de logros (ahora {key})", { key: a.current })} htmlFor="hk-ach"
                hint={t("{key} no la usa nada más aquí. F6 a F10 solas no valen: son del port y el mod las rechaza.", { key: a.suggested })}>
                <input id="hk-ach" className="input" value={key} placeholder={a.suggested} maxLength={24} autoComplete="off" spellCheck={false} onChange={(e) => setKey(e.target.value)} />
              </Field>
              <Button kind="primary" type="submit" busy={busy} disabled={busy}>{t("usar {key}", { key: (key || a.suggested).trim() })}</Button>
            </form>
          ) : null}
        </>
      ) : null}
    </section>
  );
}
