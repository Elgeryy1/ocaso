import { useEffect, useState } from "react";
import { ask } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";
import { api, errText, fmtMB, ShopState } from "../api";
import { Button, Notice, PageHead, Skeleton, useLoad } from "../ui";

// The mod store: a catalogue kept on GitHub, filtered to what the port being played can load.
// Every mod is downloaded from its own GitHub release and checked against its SHA-256.

export function Tienda({ running }: { running: boolean }) {
  const { data, error, loading, reload } = useLoad<ShopState>(() => api.shop());
  const [msg, setMsg] = useState<{ tone: "ok" | "error"; text: string } | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [stage, setStage] = useState("");

  useEffect(() => {
    if (!busy) return;
    const un = listen<[number, number, string]>("shop-progress", (e) => {
      const [done, total, what] = e.payload;
      setStage(total ? `${what}: ${Math.round((done / total) * 100)} %` : what);
    }).catch(() => () => undefined);
    return () => { setStage(""); un.then((f) => f()); };
  }, [busy]);

  async function install(id: string) {
    setMsg(null);
    setBusy(id);
    try {
      setMsg({ tone: "ok", text: await api.shopInstall(id) });
      reload();
    } catch (e) {
      setMsg({ tone: "error", text: errText(e) });
    } finally {
      setBusy(null);
    }
  }

  async function remove(id: string, name: string) {
    const ok = await ask(`Se quitan los archivos de «${name}» de este port y, si sustituyó algo, vuelve lo que había.`, { title: "Quitar mod", kind: "warning", okLabel: "quitar", cancelLabel: "cancelar" });
    if (!ok) return;
    setMsg(null);
    setBusy(id);
    try {
      setMsg({ tone: "ok", text: await api.shopRemove(id) });
      reload();
    } catch (e) {
      setMsg({ tone: "error", text: errText(e) });
    } finally {
      setBusy(null);
    }
  }

  const who = data?.port_name ?? "tu port";

  return (
    <div className="page">
      <PageHead
        title="tienda"
        line={`Mods para ${who}: solo los que funcionan con él. Cada uno se baja de su propio GitHub y se comprueba antes de instalarlo.`}
        actions={<Button kind="quiet" onClick={reload} disabled={loading || busy !== null}>volver a mirar</Button>}
      />
      {running ? <Notice tone="warn">El juego está abierto: ciérralo para instalar o quitar mods.</Notice> : null}
      {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}
      {error ? <Notice tone="error">{error}</Notice> : null}
      {data?.error ? <Notice tone="warn">{data.error}</Notice> : null}
      {loading && !data ? <Skeleton rows={3} /> : null}
      {busy ? <p className="muted" role="status">{stage || "Empezando…"}</p> : null}

      {data && !data.error && data.offers.length === 0 ? (
        <div className="empty empty--inline">
          <p>Todavía no hay mods para {who} en la tienda.</p>
        </div>
      ) : null}

      {data ? (
        <section className="cards" aria-label="Mods de la tienda">
          {data.offers.map((o) => {
            const here = o.installed !== "";
            const newer = here && o.installed !== o.build.version;
            return (
              <article key={o.id} className="card stack">
                <div className="row">
                  <h3>{o.name} <span className="muted">{o.build.version}</span></h3>
                  <div className="row">
                    {here ? <span className="pill pill--ok">instalado{newer ? ` (${o.installed})` : ""}</span> : null}
                    {o.trainer ? <span className="pill">menú de trucos</span> : null}
                  </div>
                </div>
                <p>{o.about}</p>
                <p className="muted">
                  De <a href={o.page} target="_blank" rel="noreferrer">{o.author}</a>, licencia {o.license}{o.build.size ? `, ${fmtMB(o.build.size)}` : ""}.
                  {o.trainer ? " Se carga en historia y sandbox; nunca en co-op." : ""}
                </p>
                {o.blocked ? <Notice tone="warn">{o.blocked}</Notice> : null}
                <div className="row">
                  {!here ? <Button kind="primary" onClick={() => install(o.id)} busy={busy === o.id} disabled={running || busy !== null || !!o.blocked}>instalar</Button> : null}
                  {newer ? <Button kind="primary" onClick={() => install(o.id)} busy={busy === o.id} disabled={running || busy !== null}>actualizar a {o.build.version}</Button> : null}
                  {here ? <Button kind="quiet" onClick={() => remove(o.id, o.name)} disabled={running || busy !== null}>quitar</Button> : null}
                </div>
              </article>
            );
          })}
          {data.orphans.map((i) => (
            <article key={i.id} className="card stack">
              <h3>{i.name} <span className="muted">{i.version}</span></h3>
              <p className="muted">Instalado desde la tienda, pero ya no está en ella para {who}.</p>
              <div className="row"><Button kind="quiet" onClick={() => remove(i.id, i.name)} disabled={running || busy !== null}>quitar</Button></div>
            </article>
          ))}
        </section>
      ) : null}
      <p className="muted">Los mods de la tienda también salen en «mods», donde eliges en qué perfil se cargan. Solo funcionan sin conexión, en tu partida.</p>
    </div>
  );
}
