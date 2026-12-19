import { useState } from "react";
import { api, errText, SessionRecord } from "../api";
import { t } from "../i18n";
import { Button, Notice } from "../ui";
import { VodkaCrashDetail } from "./VodkaTools";

// After a game that closed on its own: what happened in one sentence (crash.rs) and the buttons
// to try, in order. After a safe-mode game: what it says about the mods. Shown once per game.

const SEEN = "ocaso-cierre-visto";

const LINKS: Record<string, { href: string; label: string }> = {
  graphics: { href: "#graficos", label: t("bajar los gráficos") },
  heavy: { href: "#rendimiento", label: t("ver qué programas pesan") },
  ports: { href: "#ports", label: t("buscar una versión nueva") },
  diagnose: { href: "#diagnostico", label: t("comprobar la instalación") },
  mods: { href: "#tienda/instalados", label: t("ver mis mods") },
};

// `disabled`: another start is under way (busy covers only the safe one).
export function CrashCard({ last, running, onSafe, busy, disabled, isVodka }: { last: SessionRecord | null; running: boolean; onSafe: () => void; busy: boolean; disabled?: boolean; isVodka?: boolean }) {
  const [seen, setSeen] = useState(() => localStorage.getItem(SEEN) ?? "");
  const [msg, setMsg] = useState<{ tone: "ok" | "error"; text: string } | null>(null);
  const [zipping, setZipping] = useState(false);
  const [vodka, setVodka] = useState(false);
  if (!last || running || seen === last.started || (!last.crash && !last.verdict)) return null;
  const close = () => { localStorage.setItem(SEEN, last.started); setSeen(last.started); };

  if (!last.crash && last.verdict) {
    return (
      <section className="group crash crash--ok" aria-labelledby="crash-h">
        <h2 id="crash-h">{t("sin mods ha ido bien")}</h2>
        <p className="group__line">{t(last.verdict)}</p>
        <div className="row">
          <a className="btn btn--secondary" href="#tienda"><span>{t("quitar un mod de la tienda")}</span></a>
          <a className="btn btn--quiet" href="#mods"><span>{t("ver todos los mods")}</span></a>
          <Button kind="quiet" onClick={close}>{t("entendido")}</Button>
        </div>
      </section>
    );
  }

  const c = last.crash!;
  const report = async () => {
    setZipping(true);
    setMsg(null);
    try { setMsg({ tone: "ok", text: t("Informe guardado en {path}. Pásaselo a quien te ayude: lleva los registros del juego, no tus partidas.", { path: await api.zipLogs() }) }); }
    catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); }
    finally { setZipping(false); }
  };

  return (
    <section className="group crash" aria-labelledby="crash-h" role="alert">
      <h2 id="crash-h">{(() => { const title = t(c.title); return title.charAt(0).toLowerCase() + title.slice(1); })()}</h2>
      <p className="group__line">{t(c.cause)}</p>
      {c.mods.length ? <p className="muted">{t("Mods puestos: {mods}.", { mods: c.mods.join(", ") })}</p> : null}
      <div className="row">
        {c.fixes.map((f, i) => {
          if (f === "safe") return <Button key={f} kind={i === 0 ? "primary" : "secondary"} onClick={onSafe} busy={busy} disabled={disabled}>{t("jugar sin mods")}</Button>;
          if (f === "vodka") return <Button key={f} kind="secondary" onClick={() => setVodka((x) => !x)} expanded={vodka}>{vodka ? t("ocultar lo que dice VODKA") : t("qué dice VODKA y qué hacer")}</Button>;
          if (f === "help") return <Button key={f} kind="quiet" onClick={report} busy={zipping}>{t("preparar informe para pedir ayuda")}</Button>;
          const l = LINKS[f];
          return l ? <a key={f} className={"btn " + (i === 0 ? "btn--primary" : "btn--secondary")} href={l.href}><span>{l.label}</span></a> : null;
        })}
        <Button kind="quiet" onClick={close}>{t("cerrar")}</Button>
      </div>
      {c.fixes.includes("safe") ? <p className="muted">{isVodka || c.fixes.includes("vodka")
        ? t("Sin mods es solo esta partida: no se desinstala nada, y Frame Warp, Neural Rendering y el arreglo de lluvia de VODKA se apagan solo para ella. Después vuelve todo como estaba.")
        : t("Sin mods es solo esta partida: no se desinstala nada y la próxima vez vuelven a estar.")}</p> : null}
      {vodka ? <VodkaCrashDetail code={last.exit_code ?? null} /> : null}
      {c.evidence.length ? (
        <details className="crash__log">
          <summary>{t("lo que dice el registro")}</summary>
          <ul>{c.evidence.map((l) => <li key={l}><code>{l}</code></li>)}</ul>
        </details>
      ) : null}
      {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}
    </section>
  );
}
