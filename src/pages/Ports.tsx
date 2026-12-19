import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, errText, fmt1, FoundPort, Overview, PortOffer, PortsState, PortView } from "../api";
import { Button, MoreMenu, Notice, PageHead, Skeleton } from "../ui";
import { t } from "../i18n";
import { LarpSetup } from "./LarpSetup";
import { ask } from "../confirm";

// Every program that can run the game, side by side. LarpCity is the one Ocaso drives fully and
// "jugar" uses the active one; ReVIctory, Darner and VODKA open with their own menus. The catalogue below
// reads each project's latest official release live from where it publishes now (GitHub, or the forge
// it moved to after GitHub's legal takedown). Removing a port only takes it off the list: its folder,
// saves and shader cache stay where they are.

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
    const dir = await open({ directory: true, title: t("Carpeta de LarpCity, Darner, ReVIctory o VODKA") });
    if (typeof dir === "string") await act("add", () => api.portsAdd(dir), t("Añadido a tus ports."));
  };
  const install = async (o: PortOffer) => {
    const dir = await open({ directory: true, title: t("¿Dónde instalo {name}? (se crea una carpeta nueva dentro)", { name: o.name }) });
    if (typeof dir !== "string") return;
    if (o.kind !== "larpcity") {
      await act(`install-${o.kind}`, () => api.portsInstall(o.kind, dir), t("{name} instalado. Ábrelo desde su tarjeta: la primera vez prepara sus gráficos y tarda.", { name: o.name }));
      return;
    }
    // LarpCity comes without its game folder: Ocaso does configure.cmd's job right after.
    const box: { st?: PortsState } = {};
    await act("install-larpcity", async () => (box.st = await api.portsInstall(o.kind, dir)));
    if (box.st?.installed) {
      setSetupId(box.st.installed);
      setMsg(box.st.carried?.length
        ? t("LarpCity instalado: {carried}. Repasa aquí debajo que todo esté bien.", { carried: box.st.carried.map((c) => t(c)).join(t(" y ")) })
        : t("LarpCity instalado. Ahora dile dónde está el juego, aquí debajo."));
    }
  };
  const detect = () => act("detect", async () => { setFound(await api.portsDetect()); });
  const remove = async (p: PortView) => {
    if (!(await ask(t("¿Quitar «{name}» de la lista?\n\nSu carpeta ({root}) se queda como está, con sus partidas y su caché. Puedes volver a añadirla cuando quieras.", { name: p.name, root: p.root }), { kind: "warning", okLabel: t("quitar"), cancelLabel: t("cancelar") }))) return;
    act(`rm-${p.id}`, () => api.portsRemove(p.id), t("«{name}» ya no está en la lista. Su carpeta sigue en su sitio.", { name: p.name }));
  };
  // Switching only picks which LarpCity «jugar» opens. One without a shader cache is said out loud:
  // its first game spends 30 to 60 minutes building it, and the player's own cache is in the other.
  const pickPort = async (p: PortView) => {
    if (!p.has_cache) {
      const withCache = st?.ports.find((q) => q.managed && q.has_cache && q.id !== p.id);
      const extra = withCache ? t("\n\n«{name}» ya tiene la suya: con ese no esperas.", { name: withCache.name }) : "";
      if (!(await ask(t("«{name}» aún no tiene caché de shaders.\n\nLa primera partida con él tardará de 30 a 60 minutos en prepararla.{extra}\n\n¿Usarlo igualmente?", { name: p.name, extra }), { kind: "warning" }))) return;
    }
    act(`on-${p.id}`, () => api.portsActivate(p.id), t("Ahora «jugar» abre «{name}».", { name: p.name }));
  };
  const rename = (p: PortView) => act(`rn-${p.id}`, async () => { const r = await api.portsRename(p.id, name); setEditing(null); return r; });
  const gameDir = async (p: PortView) => {
    if (p.scripted) return act(`gd-${p.id}`, () => api.portsGameDir(p.id));
    const dir = await open({ directory: true, title: t("Carpeta del juego (la que tiene game_scarlett_master.exe)") });
    if (typeof dir === "string") await act(`gd-${p.id}`, () => api.portsGameDir(p.id, dir));
  };

  const pct = progress && progress.total ? Math.min(100, (progress.done / progress.total) * 100) : 0;
  const offerOf = (kind: string) => offers?.find((o) => o.kind === kind);
  const bar = (label: string) => (
    <div className="progress" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(pct)} aria-label={label}>
      <div className="progress__bar" style={{ transform: `scaleX(${pct / 100})` }} />
      <span className="progress__label">{progress?.stage ? t(progress.stage) : t("preparando")} {progress?.total ? `${Math.round(pct)} %` : ""}</span>
    </div>
  );

  return (
    <div className="page">
      <PageHead
        title={t("ports")}
        line={t("Los programas que hacen funcionar el juego en tu PC. Puedes tener varios y elegir con cuál juegas. Cada uno guarda sus propias partidas y su caché.")}
      />
      {running ? <Notice tone="warn">{t("Cierra el juego para instalar, cambiar o quitar ports.")}</Notice> : null}
      {err ? <Notice tone="error">{t(err)}</Notice> : null}
      {msg ? <Notice tone="ok">{t(msg)}</Notice> : null}

      {setupId ? (
        <section className="card card--sun stack" aria-labelledby="setup-h">
          <h2 id="setup-h">{t("configurar {name}", { name: st?.ports.find((p) => p.id === setupId)?.name ?? "LarpCity" })}</h2>
          <LarpSetup id={setupId} activate playButton onChange={(s) => { if (s.ready) { load(); refresh(); } }} />
          <div className="row"><Button onClick={() => setSetupId(null)}>{t("cerrar")}</Button></div>
        </section>
      ) : null}

      <section className="stack" aria-labelledby="mine-h">
        <h2 id="mine-h">{t("tus ports")}</h2>
        {!st ? <Skeleton rows={2} /> : st.ports.length === 0 ? (
          <div className="empty empty--inline"><p>{t("Todavía no tienes ninguno. Instala uno de abajo o añade la carpeta donde ya lo tengas.")}</p></div>
        ) : (
          <div className="cards">
            {st.ports.map((p) => {
              const o = offerOf(p.kind);
              const own = !p.managed || p.kind === "vodka";
              const behind = own && o?.latest && p.installed !== o.latest;
              // A port that will get no new versions (ReVIctory): no update to look for once it has the last one.
              const frozen = !!st.kinds.find((k) => k.kind === p.kind)?.frozen;
              // The update is the main action of the port you play with, when it is behind and all is well.
              const updateFirst = !!behind && p.ok && p.managed && p.active && !p.needs_setup && !p.missing_drive;
              return (
                <article key={p.id} className={"card port-card" + (p.active ? " card--active" : "")} aria-label={p.name}>
                  <div className="row port-card__pills">
                    {p.active ? <span className="pill pill--sun">{t("con este juegas")}</span> : null}
                    {!p.managed ? <span className="pill">{t("menú propio")}</span> : null}
                    {p.missing_drive ? <span className="pill pill--bad">{t("disco {drive} desconectado", { drive: p.missing_drive })}</span> : p.needs_setup ? <span className="pill pill--bad">{t("falta configurar")}</span> : !p.ok ? <span className="pill pill--bad">{t("no se encuentra")}</span> : p.game_ok ? <span className="pill pill--ok">{t("juego encontrado")}</span> : <span className="pill pill--bad">{t("falta el juego")}</span>}
                    {p.managed && p.ok && !p.missing_drive ? (p.has_cache ? <span className="pill pill--ok">{t("caché hecha")}</span> : <span className="pill pill--bad">{t("sin caché todavía")}</span>) : null}
                    {behind ? <span className="pill pill--sun">{t("hay versión nueva")}</span> : null}
                    {frozen ? <span className="pill">{t("sin actualizaciones")}</span> : null}
                  </div>
                  {editing === p.id ? (
                    <div className="row">
                      <label className="visually-hidden" htmlFor={`name-${p.id}`}>{t("Nombre")}</label>
                      <input id={`name-${p.id}`} className="input" value={name} maxLength={60} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter") rename(p); if (e.key === "Escape") setEditing(null); }} autoFocus />
                      <Button onClick={() => rename(p)} busy={busy === `rn-${p.id}`}>{t("guardar")}</Button>
                    </div>
                  ) : (
                    <span className="card__title">{p.name}</span>
                  )}
                  <span className="card__line">
                    {KIND_NAME[p.kind] ?? p.kind} {p.installed || (p.managed ? "" : t("(versión desconocida)"))}
                    {behind ? t(", la última es {v}", { v: o!.latest }) : ""}
                  </span>
                  <span className="card__meta">{p.ok ? p.root : t(p.error ?? "")}</span>
                  {busy === `up-${p.id}` ? bar(t("Actualizando {name}", { name: p.name })) : null}
                  {/* One action at the bottom (the one that matters now), the rest in «⋯». */}
                  <div className="card__foot port-card__foot">
                    {p.missing_drive ? <Button kind="primary" onClick={() => act(`look-${p.id}`, load)} busy={busy === `look-${p.id}`}>{t("ya está conectado")}</Button>
                      : p.managed && p.needs_setup ? <Button kind="primary" onClick={() => setSetupId(p.id)} disabled={setupId === p.id}>{t("configurar")}</Button>
                      : !p.managed && p.ok ? <Button kind="primary" onClick={() => act(`op-${p.id}`, () => api.portsOpen(p.id))} busy={busy === `op-${p.id}`} disabled={running || busy !== null}>{t("abrir")}</Button>
                      : p.managed && !p.active && p.ok ? <Button kind={p.has_cache ? "primary" : "secondary"} onClick={() => pickPort(p)} busy={busy === `on-${p.id}`} disabled={running}>{t("usar este")}</Button>
                      : updateFirst ? <Button kind="primary" onClick={() => act(`up-${p.id}`, () => api.portsUpdate(p.id))} busy={busy === `up-${p.id}`} disabled={running || busy !== null}>{t("actualizar a {v}", { v: o!.latest })}</Button>
                      : p.managed && p.ok ? <Button onClick={() => setSetupId(p.id)} disabled={setupId === p.id}>{t("configurar")}</Button>
                      : <span />}
                    <MoreMenu label={t("Más opciones de {name}", { name: p.name })} items={[
                      ...(p.managed && p.ok && !p.needs_setup && !p.missing_drive && (updateFirst || !p.active) ? [{ label: t("configurar"), onClick: () => setSetupId(p.id), disabled: setupId === p.id }] : []),
                      ...(own && p.ok && !updateFirst && !(frozen && !behind) ? [{ label: behind ? t("actualizar a {v}", { v: o!.latest }) : t("buscar actualización"), onClick: () => act(`up-${p.id}`, () => api.portsUpdate(p.id)), disabled: running || busy !== null }] : []),
                      ...(!p.managed && p.ok ? [{ label: p.scripted ? t("elegir el juego") : t("carpeta del juego"), onClick: () => gameDir(p), disabled: busy !== null }] : []),
                      ...(editing !== p.id ? [{ label: t("cambiar nombre"), onClick: () => { setEditing(p.id); setName(p.name); } }] : []),
                      { label: t("quitar de la lista"), onClick: () => remove(p), disabled: running || busy === `rm-${p.id}`, danger: true },
                    ]} />
                  </div>
                </article>
              );
            })}
          </div>
        )}
        {st?.ports.some((p) => !p.managed) ? <p className="muted">{t("Los controles y el online de Ocaso son para LarpCity y VODKA. Darner y ReVIctory se ajustan desde su propio menú.")}</p> : null}
      </section>

      <section className="stack" aria-labelledby="cat-h">
        <h2 id="cat-h">{t("ports que puedes tener")}</h2>
        <p className="muted">{t("Los mejores que hay ahora: los originales, con más gente usándolos, que se actualizan a menudo y publican descargas que Ocaso puede comprobar. Las versiones se leen ahora mismo de donde publica cada uno: GitHub o, si GitHub lo ha retirado, su página nueva.")}</p>
        {offers === null ? <Skeleton rows={3} /> : (
          <div className="cards">
            {offers.map((o) => {
              const have = st?.ports.some((p) => p.kind === o.kind);
              return (
                <article key={o.kind} className={"card" + (o.kind === "vodka" ? " card--sun" : "")} aria-label={o.name}>
                  <div className="row">
                    {o.kind === "vodka" ? <span className="pill pill--sun">{t("recomendado")}</span> : null}
                    {have ? <span className="pill pill--ok">{t("ya lo tienes")}</span> : null}
                    {o.frozen ? <span className="pill">{t("sin actualizaciones")}</span> : null}
                  </div>
                  <span className="card__title">{o.name}</span>
                  <span className="card__line">{t(o.about)}</span>
                  <span className="card__line"><strong>{t(o.best_for)}</strong></span>
                  {o.warn ? <span className="card__meta">{t(o.warn)}</span> : null}
                  <span className="card__meta">
                    {o.error ? t("No se pudo leer su última versión: {error}", { error: t(o.error) }) : o.source ? t("Última versión: {latest}, del {published}{size}, en {source}.", { latest: o.latest, published: o.published, size: o.size ? `, ${mb(o.size)}` : "", source: o.source }) : t("Última versión: {latest}, del {published}{size}.", { latest: o.latest, published: o.published, size: o.size ? `, ${mb(o.size)}` : "" })}
                  </span>
                  {o.note ? <span className="card__meta">{t(o.note)}</span> : null}
                  {busy === `install-${o.kind}` ? bar(t("Instalando {name}", { name: o.name })) : null}
                  <div className="card__actions">
                    {o.how === "install" ? (
                      <Button kind={have ? "secondary" : "primary"} onClick={() => install(o)} busy={busy === `install-${o.kind}`} disabled={running || busy !== null || !!o.error}>
                        {have ? t("instalar otro") : t("instalar")}
                      </Button>
                    ) : (
                      <Button onClick={addFolder} disabled={running || busy !== null}>{t("ya lo tengo: elegir carpeta")}</Button>
                    )}
                    <Button kind="quiet" onClick={() => openUrl(o.page).catch((e) => setErr(errText(e)))}>{t("ver su página")}</Button>
                  </div>
                </article>
              );
            })}
          </div>
        )}
      </section>

      <section className="group" aria-labelledby="add-h">
        <div className="group__head"><h2 id="add-h">{t("ya tengo uno")}</h2></div>
        <p className="group__line">{t("Si ya tienes LarpCity, Darner, ReVIctory o VODKA en una carpeta, añádelo sin descargar nada.")}</p>
        <div className="row">
          <Button onClick={addFolder} busy={busy === "add"} disabled={running || busy !== null}>{t("elegir carpeta")}</Button>
          <Button kind="quiet" onClick={detect} busy={busy === "detect"} disabled={busy !== null}>{t("buscar en este PC")}</Button>
        </div>
        {found ? (found.length ? (
          <ul className="plain">
            {found.map((f) => (
              <li key={f.path} className="row">
                <span className="pill">{KIND_NAME[f.kind] ?? f.kind}</span>
                <code>{f.path}</code>
                <Button kind="quiet" onClick={() => act("add", () => api.portsAdd(f.path), t("Añadido a tus ports."))} disabled={running || busy !== null}>{t("añadir")}</Button>
              </li>
            ))}
          </ul>
        ) : <p className="muted">{t("No he encontrado otros ports en este PC.")}</p>) : null}
      </section>
    </div>
  );
}
