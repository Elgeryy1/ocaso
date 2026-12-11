import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, errText, fmt1, FoundPort, Overview, PortOffer, PortsState, PortView } from "../api";
import { Button, Notice, PageHead, Skeleton } from "../ui";
import { LarpSetup } from "./LarpSetup";

// Every program that can run the game, side by side. LarpCity is the one Ocaso drives fully and
// "jugar" uses the active one; ReVIctory, Darner and VODKA open with their own menus. The catalogue below
// reads each project's latest official release live from GitHub. Removing a port only takes it off
// the list: its folder, saves and shader cache stay where they are.

const KIND_NAME: Record<string, string> = { larpcity: "LarpCity", revictory: "ReVIctory", darner: "Darner", vodka: "VODKA" };
const mb = (b: number) => (b >= 1073741824 ? `${fmt1(b / 1073741824)} GB` : `${Math.round(b / 1048576)} MB`);

export function Ports({ ov, refresh }: { ov: Overview; refresh: () => void }) {
  const running = !!ov.running_pid;
  const [st, setSt] = useState<PortsState | null>(null);
  const [offers, setOffers] = useState<PortOffer[] | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [msg, setMsg] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [found, setFound] = useState<FoundPort[] | null>(null);
  const [progress, setProgress] = useState<{ done: number; total: number; stage: string } | null>(null);
  const [editing, setEditing] = useState<string | null>(null);
  const [name, setName] = useState("");
  // The LarpCity whose setup (game folder, NVIDIA) is open, if any.
  const [setupId, setSetupId] = useState<string | null>(null);

  const load = () => api.portsList().then((s) => { setSt(s); setErr(null); }).catch((e) => setErr(errText(e)));
  useEffect(() => {
    load();
    api.portsCatalog().then(setOffers).catch(() => setOffers([]));
    const un = listen<[number, number, string]>("port-progress", (e) => setProgress({ done: e.payload[0], total: e.payload[1], stage: e.payload[2] })).catch(() => () => undefined);
    return () => { un.then((f) => f()); };
  }, []);

  const act = async (key: string, f: () => Promise<PortsState | string | void>, ok?: string) => {
    setBusy(key);
    setErr(null);
    setMsg(null);
    try {
      const r = await f();
      if (typeof r === "string") setMsg(r);
      else if (r) setSt(r);
      if (ok) setMsg(ok);
      if (typeof r === "string") await load();
      refresh();
    } catch (e) {
      setErr(errText(e));
    } finally {
      setBusy(null);
      setProgress(null);
    }
  };

  const addFolder = async () => {
    const dir = await open({ directory: true, title: "Carpeta de LarpCity, Darner, ReVIctory o VODKA" });
    if (typeof dir === "string") await act("add", () => api.portsAdd(dir), "Añadido a tus ports.");
  };
  const install = async (o: PortOffer) => {
    const dir = await open({ directory: true, title: `¿Dónde instalo ${o.name}? (se crea una carpeta nueva dentro)` });
    if (typeof dir !== "string") return;
    if (o.kind !== "larpcity") {
      await act(`install-${o.kind}`, () => api.portsInstall(o.kind, dir), `${o.name} instalado. Ábrelo desde su tarjeta: la primera vez prepara sus gráficos y tarda.`);
      return;
    }
    // LarpCity comes without its game folder: Ocaso does configure.cmd's job right after.
    const box: { st?: PortsState } = {};
    await act("install-larpcity", async () => (box.st = await api.portsInstall(o.kind, dir)));
    if (box.st?.installed) {
      setSetupId(box.st.installed);
      setMsg(box.st.carried?.length
        ? `LarpCity instalado: ${box.st.carried.join(" y ")}. Repasa aquí debajo que todo esté bien.`
        : "LarpCity instalado. Ahora dile dónde está el juego, aquí debajo.");
    }
  };
  const detect = () => act("detect", async () => { setFound(await api.portsDetect()); });
  const remove = (p: PortView) => {
    if (!window.confirm(`¿Quitar «${p.name}» de la lista?\n\nSu carpeta (${p.root}) se queda como está, con sus partidas y su caché. Puedes volver a añadirla cuando quieras.`)) return;
    act(`rm-${p.id}`, () => api.portsRemove(p.id), `«${p.name}» ya no está en la lista. Su carpeta sigue en su sitio.`);
  };
  // Switching only picks which LarpCity «jugar» opens. One without a shader cache is said out loud:
  // its first game spends 30 to 60 minutes building it, and the player's own cache is in the other.
  const pickPort = (p: PortView) => {
    if (!p.has_cache) {
      const withCache = st?.ports.find((q) => q.managed && q.has_cache && q.id !== p.id);
      const extra = withCache ? `\n\n«${withCache.name}» ya tiene la suya: con ese no esperas.` : "";
      if (!window.confirm(`«${p.name}» aún no tiene caché de shaders.\n\nLa primera partida con él tardará de 30 a 60 minutos en prepararla.${extra}\n\n¿Usarlo igualmente?`)) return;
    }
    act(`on-${p.id}`, () => api.portsActivate(p.id), `Ahora «jugar» abre «${p.name}».`);
  };
  const rename = (p: PortView) => act(`rn-${p.id}`, async () => { const r = await api.portsRename(p.id, name); setEditing(null); return r; });
  const gameDir = async (p: PortView) => {
    if (p.scripted) return act(`gd-${p.id}`, () => api.portsGameDir(p.id));
    const dir = await open({ directory: true, title: "Carpeta del juego (la que tiene game_scarlett_master.exe)" });
    if (typeof dir === "string") await act(`gd-${p.id}`, () => api.portsGameDir(p.id, dir));
  };

  const pct = progress && progress.total ? Math.min(100, (progress.done / progress.total) * 100) : 0;
  const offerOf = (kind: string) => offers?.find((o) => o.kind === kind);
  const bar = (label: string) => (
    <div className="progress" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(pct)} aria-label={label}>
      <div className="progress__bar" style={{ transform: `scaleX(${pct / 100})` }} />
      <span className="progress__label">{progress?.stage ?? "preparando"} {progress?.total ? `${Math.round(pct)} %` : ""}</span>
    </div>
  );

  return (
    <div className="page">
      <PageHead
        title="ports"
        line="Los programas que hacen funcionar el juego en tu PC. Puedes tener varios y elegir con cuál juegas. Cada uno guarda sus propias partidas y su caché."
      />
      {running ? <Notice tone="warn">Cierra el juego para instalar, cambiar o quitar ports.</Notice> : null}
      {err ? <Notice tone="error">{err}</Notice> : null}
      {msg ? <Notice tone="ok">{msg}</Notice> : null}

      {setupId ? (
        <section className="card card--sun stack" aria-labelledby="setup-h">
          <h2 id="setup-h">configurar {st?.ports.find((p) => p.id === setupId)?.name ?? "LarpCity"}</h2>
          <LarpSetup id={setupId} activate playButton onChange={(s) => { if (s.ready) { load(); refresh(); } }} />
          <div className="row"><Button onClick={() => setSetupId(null)}>cerrar</Button></div>
        </section>
      ) : null}

      <section className="stack" aria-labelledby="mine-h">
        <h2 id="mine-h">tus ports</h2>
        {!st ? <Skeleton rows={2} /> : st.ports.length === 0 ? (
          <div className="empty empty--inline"><p>Todavía no tienes ninguno. Instala uno de abajo o añade la carpeta donde ya lo tengas.</p></div>
        ) : (
          <div className="cards">
            {st.ports.map((p) => {
              const o = offerOf(p.kind);
              const own = !p.managed || p.kind === "vodka";
              const behind = own && o?.latest && p.installed !== o.latest;
              return (
                <article key={p.id} className={"card" + (p.active ? " card--active" : "")} aria-label={p.name}>
                  <div className="row">
                    {p.active ? <span className="pill pill--sun">con este juegas</span> : null}
                    {!p.managed ? <span className="pill">menú propio</span> : null}
                    {p.missing_drive ? <span className="pill pill--bad">disco {p.missing_drive} desconectado</span> : p.needs_setup ? <span className="pill pill--bad">falta configurar</span> : !p.ok ? <span className="pill pill--bad">no se encuentra</span> : p.game_ok ? <span className="pill pill--ok">juego encontrado</span> : <span className="pill pill--bad">falta el juego</span>}
                    {p.managed && p.ok && !p.missing_drive ? (p.has_cache ? <span className="pill pill--ok">caché hecha</span> : <span className="pill pill--bad">sin caché todavía</span>) : null}
                    {behind ? <span className="pill pill--sun">hay versión nueva</span> : null}
                  </div>
                  {editing === p.id ? (
                    <div className="row">
                      <label className="visually-hidden" htmlFor={`name-${p.id}`}>Nombre</label>
                      <input id={`name-${p.id}`} className="input" value={name} maxLength={60} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter") rename(p); if (e.key === "Escape") setEditing(null); }} autoFocus />
                      <Button onClick={() => rename(p)} busy={busy === `rn-${p.id}`}>guardar</Button>
                    </div>
                  ) : (
                    <span className="card__title">{p.name}</span>
                  )}
                  <span className="card__line">
                    {KIND_NAME[p.kind] ?? p.kind} {p.installed || (p.managed ? "" : "(versión desconocida)")}
                    {behind ? `, la última es ${o!.latest}` : ""}
                  </span>
                  <span className="card__meta">{p.ok ? p.root : p.error}</span>
                  {busy === `up-${p.id}` ? bar(`Actualizando ${p.name}`) : null}
                  <div className="card__actions">
                    {p.missing_drive ? <Button kind="primary" onClick={() => act(`look-${p.id}`, load)} busy={busy === `look-${p.id}`}>ya está conectado</Button> : null}
                    {p.managed && !p.active && p.ok ? <Button kind={p.has_cache ? "primary" : "secondary"} onClick={() => pickPort(p)} busy={busy === `on-${p.id}`} disabled={running}>usar este</Button> : null}
                    {p.managed && (p.ok || p.needs_setup) ? <Button kind={p.needs_setup ? "primary" : "quiet"} onClick={() => setSetupId(p.id)} disabled={setupId === p.id}>configurar</Button> : null}
                    {!p.managed && p.ok ? <Button kind="primary" onClick={() => act(`op-${p.id}`, () => api.portsOpen(p.id))} busy={busy === `op-${p.id}`} disabled={running || busy !== null}>abrir</Button> : null}
                    {own && p.ok ? <Button onClick={() => act(`up-${p.id}`, () => api.portsUpdate(p.id))} busy={busy === `up-${p.id}`} disabled={running || busy !== null}>{behind ? `actualizar a ${o!.latest}` : "buscar actualización"}</Button> : null}
                    {!p.managed && p.ok ? <Button kind="quiet" onClick={() => gameDir(p)} busy={busy === `gd-${p.id}`} disabled={busy !== null}>{p.scripted ? "elegir el juego" : "carpeta del juego"}</Button> : null}
                    {editing !== p.id ? <Button kind="quiet" onClick={() => { setEditing(p.id); setName(p.name); }}>cambiar nombre</Button> : null}
                    <Button kind="quiet" onClick={() => remove(p)} busy={busy === `rm-${p.id}`} disabled={running}>quitar de la lista</Button>
                  </div>
                </article>
              );
            })}
          </div>
        )}
        {st?.ports.some((p) => !p.managed) ? <p className="muted">Los controles y el co-op de Ocaso son solo para LarpCity. Darner y ReVIctory se ajustan desde su propio menú.</p> : null}
      </section>

      <section className="stack" aria-labelledby="cat-h">
        <h2 id="cat-h">ports que puedes tener</h2>
        <p className="muted">Los mejores que hay ahora: los originales, con más gente usándolos, que se actualizan a menudo y publican descargas que Ocaso puede comprobar. Las versiones se leen ahora mismo de su GitHub.</p>
        {offers === null ? <Skeleton rows={3} /> : (
          <div className="cards">
            {offers.map((o) => {
              const have = st?.ports.some((p) => p.kind === o.kind);
              return (
                <article key={o.kind} className={"card" + (o.kind === "larpcity" ? " card--sun" : "")} aria-label={o.name}>
                  <div className="row">
                    {o.kind === "larpcity" ? <span className="pill pill--sun">recomendado</span> : null}
                    {have ? <span className="pill pill--ok">ya lo tienes</span> : null}
                  </div>
                  <span className="card__title">{o.name}</span>
                  <span className="card__line">{o.about}</span>
                  <span className="card__line"><strong>{o.best_for}</strong></span>
                  {o.warn ? <span className="card__meta">{o.warn}</span> : null}
                  <span className="card__meta">
                    {o.error ? `No se pudo leer su última versión: ${o.error}` : `Última versión: ${o.latest}, del ${o.published}${o.size ? `, ${mb(o.size)}` : ""}.`}
                  </span>
                  {busy === `install-${o.kind}` ? bar(`Instalando ${o.name}`) : null}
                  <div className="card__actions">
                    {o.how === "install" ? (
                      <Button kind={have ? "secondary" : "primary"} onClick={() => install(o)} busy={busy === `install-${o.kind}`} disabled={running || busy !== null || !!o.error}>
                        {have ? "instalar otro" : "instalar"}
                      </Button>
                    ) : (
                      <Button onClick={addFolder} disabled={running || busy !== null}>ya lo tengo: elegir carpeta</Button>
                    )}
                    <Button kind="quiet" onClick={() => openUrl(o.how === "update" ? `https://github.com/${o.repo}` : o.page)}>ver en GitHub</Button>
                  </div>
                </article>
              );
            })}
          </div>
        )}
      </section>

      <section className="group" aria-labelledby="add-h">
        <div className="group__head"><h2 id="add-h">ya tengo uno</h2></div>
        <p className="group__line">Si ya tienes LarpCity, Darner, ReVIctory o VODKA en una carpeta, añádelo sin descargar nada.</p>
        <div className="row">
          <Button onClick={addFolder} busy={busy === "add"} disabled={running || busy !== null}>elegir carpeta</Button>
          <Button kind="quiet" onClick={detect} busy={busy === "detect"} disabled={busy !== null}>buscar en este PC</Button>
        </div>
        {found ? (found.length ? (
          <ul className="plain">
            {found.map((f) => (
              <li key={f.path} className="row">
                <span className="pill">{KIND_NAME[f.kind] ?? f.kind}</span>
                <code>{f.path}</code>
                <Button kind="quiet" onClick={() => act("add", () => api.portsAdd(f.path), "Añadido a tus ports.")} disabled={running || busy !== null}>añadir</Button>
              </li>
            ))}
          </ul>
        ) : <p className="muted">No he encontrado otros ports en este PC.</p>) : null}
      </section>
    </div>
  );
}
