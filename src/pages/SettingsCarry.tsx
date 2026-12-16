import { useEffect, useState } from "react";
import { api, errText, PortView } from "../api";
import { Migration, vodkaTools } from "../api-vodka-tools";
import { t } from "../i18n";
import { Button, Field, Notice, Select } from "../ui";

// Bring the F10 settings (settings.ini) from another LarpCity or VODKA into the one in use: only
// keys both have, with a value the one in use accepts (vodka_diag.rs). The rest is listed, never
// guessed. A copy of the file is kept first.

const STATUS: Record<string, string> = {
  copiar: t("se copia"), igual: t("ya es igual"), no_existe: t("no existe aquí"), no_valido: t("valor que aquí no vale"),
};

export function SettingsCarry({ running }: { running: boolean }) {
  const [ports, setPorts] = useState<PortView[]>([]);
  const [from, setFrom] = useState("");
  const [m, setM] = useState<Migration | null>(null);
  const [pick, setPick] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<{ tone: "ok" | "error" | "info"; text: string } | null>(null);

  useEffect(() => {
    api.portsList().then((s) => {
      const others = s.ports.filter((p) => !p.active && (p.kind === "larpcity" || p.kind === "vodka"));
      setPorts(others);
      setFrom((f) => f || others[0]?.id || "");
    }).catch(() => setPorts([]));
  }, []);

  if (!ports.length) return null;

  async function compare() {
    setMsg(null); setM(null); setBusy(true);
    try { const r = await vodkaTools.settingsCompare(from); setM(r); setPick(r.moves.filter((x) => x.status === "copiar").map((x) => x.key)); }
    catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); }
    finally { setBusy(false); }
  }

  async function apply() {
    setBusy(true); setMsg(null);
    try {
      const n = await vodkaTools.settingsMigrate(from, pick);
      setMsg({ tone: "ok", text: n ? t("{n} ajustes copiados. La copia del archivo anterior está en las copias de configuración.", { n }) : t("No había nada que copiar.") });
      setM(null);
    } catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); }
    finally { setBusy(false); }
  }

  const copyable = m?.moves.filter((x) => x.status === "copiar") ?? [];
  const others = m?.moves.filter((x) => x.status === "no_existe" || x.status === "no_valido") ?? [];
  return (
    <section className="group" aria-labelledby="sv-carry">
      <h2 id="sv-carry">{t("traer los ajustes de otro port")}</h2>
      <p className="group__line">{t("Copia los ajustes del menú F10 (settings.ini) de otro LarpCity o VODKA al que usas, solo los que existen en los dos y con un valor que este acepta. Los demás se quedan como están y te digo cuáles.")}</p>
      <div className="inline-form">
        <Field label={t("Traer desde")} htmlFor="carry-from">
          <Select id="carry-from" value={from} options={ports.map((p) => p.id)} labels={(id) => ports.find((p) => p.id === id)?.name ?? id} onChange={(v) => { setFrom(v); setM(null); }} />
        </Field>
        <Button onClick={compare} busy={busy && !m} disabled={busy || !from}>{t("comparar")}</Button>
      </div>
      {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}
      {m ? (
        <div className="stack">
          {copyable.length ? (
            <div className="plain" role="group" aria-labelledby="carry-legend">
              <p id="carry-legend">{t("De {from} a {to}:", { from: m.from_name, to: m.to_name })}</p>
              {copyable.map((x) => (
                <label key={x.key} className="check-inline">
                  <input type="checkbox" checked={pick.includes(x.key)} onChange={(e) => setPick((p) => (e.target.checked ? [...p, x.key] : p.filter((k) => k !== x.key)))} />
                  <code>{x.key}</code> {x.to} → <strong>{x.from}</strong>
                </label>
              ))}
            </div>
          ) : <p className="muted">{t("Los ajustes que tienen en común ya son iguales.")}</p>}
          {others.length ? (
            <details className="disclosure">
              <summary>{t("{n} ajustes que no se copian", { n: others.length })}</summary>
              <ul>{others.map((x) => <li key={x.key}><code>{x.key} = {x.from}</code>: {STATUS[x.status]}</li>)}</ul>
            </details>
          ) : null}
          {m.only_target.length ? <p className="field__hint">{t("Solo los tiene {to} y se quedan como están: {keys}.", { to: m.to_name, keys: m.only_target.join(", ") })}</p> : null}
          {copyable.length ? <div className="row"><Button kind="primary" onClick={apply} busy={busy} disabled={busy || running || !pick.length}>{t("copiar {n} ajustes", { n: pick.length })}</Button></div> : null}
          {running ? <p className="field__hint">{t("Cierra el juego para copiar ajustes.")}</p> : null}
        </div>
      ) : null}
    </section>
  );
}
