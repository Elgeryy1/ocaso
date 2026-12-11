import { useState } from "react";
import { api, errText, SessionRecord } from "../api";
import { Button, Notice } from "../ui";

// After a game that closed on its own: what happened in one sentence (crash.rs) and the buttons
// to try, in order. After a safe-mode game: what it says about the mods. Shown once per game.

const SEEN = "ocaso-cierre-visto";

const LINKS: Record<string, { href: string; label: string }> = {
  graphics: { href: "#graficos", label: "bajar los gráficos" },
  heavy: { href: "#rendimiento", label: "ver qué programas pesan" },
  ports: { href: "#ports", label: "buscar una versión nueva" },
  diagnose: { href: "#diagnostico", label: "comprobar la instalación" },
  mods: { href: "#tienda", label: "ver mis mods" },
};

export function CrashCard({ last, running, onSafe, busy }: { last: SessionRecord | null; running: boolean; onSafe: () => void; busy: boolean }) {
  const [seen, setSeen] = useState(() => localStorage.getItem(SEEN) ?? "");
  const [msg, setMsg] = useState<{ tone: "ok" | "error"; text: string } | null>(null);
  const [zipping, setZipping] = useState(false);
  if (!last || running || seen === last.started || (!last.crash && !last.verdict)) return null;
  const close = () => { localStorage.setItem(SEEN, last.started); setSeen(last.started); };

  if (!last.crash && last.verdict) {
    return (
      <section className="group crash crash--ok" aria-labelledby="crash-h">
        <h2 id="crash-h">sin mods ha ido bien</h2>
        <p className="group__line">{last.verdict}</p>
        <div className="row">
          <a className="btn btn--secondary" href="#tienda"><span>quitar un mod de la tienda</span></a>
          <a className="btn btn--quiet" href="#mods"><span>ver todos los mods</span></a>
          <Button kind="quiet" onClick={close}>entendido</Button>
        </div>
      </section>
    );
  }

  const c = last.crash!;
  const report = async () => {
    setZipping(true);
    setMsg(null);
    try { setMsg({ tone: "ok", text: `Informe guardado en ${await api.zipLogs()}. Pásaselo a quien te ayude: lleva los registros del juego, no tus partidas.` }); }
    catch (e) { setMsg({ tone: "error", text: errText(e) }); }
    finally { setZipping(false); }
  };

  return (
    <section className="group crash" aria-labelledby="crash-h" role="alert">
      <h2 id="crash-h">{c.title.charAt(0).toLowerCase() + c.title.slice(1)}</h2>
      <p className="group__line">{c.cause}</p>
      {c.mods.length ? <p className="muted">Mods puestos: {c.mods.join(", ")}.</p> : null}
      <div className="row">
        {c.fixes.map((f, i) => {
          if (f === "safe") return <Button key={f} kind={i === 0 ? "primary" : "secondary"} onClick={onSafe} busy={busy} disabled={busy}>jugar sin mods</Button>;
          if (f === "help") return <Button key={f} kind="quiet" onClick={report} busy={zipping}>preparar informe para pedir ayuda</Button>;
          const l = LINKS[f];
          return l ? <a key={f} className={"btn " + (i === 0 ? "btn--primary" : "btn--secondary")} href={l.href}><span>{l.label}</span></a> : null;
        })}
        <Button kind="quiet" onClick={close}>cerrar</Button>
      </div>
      {c.fixes.includes("safe") ? <p className="muted">Sin mods es solo esta partida: no se desinstala nada y la próxima vez vuelven a estar.</p> : null}
      {c.evidence.length ? (
        <details className="crash__log">
          <summary>lo que dice el registro</summary>
          <ul>{c.evidence.map((l) => <li key={l}><code>{l}</code></li>)}</ul>
        </details>
      ) : null}
      {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}
    </section>
  );
}
