import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, errText, fmtMB, OnlineMod, OnlineProgress, OnlineState, Overview } from "../api";
import { t } from "../i18n";
import { Button, Notice, PageHead, Skeleton } from "../ui";

// Online: the two community multiplayer mods (online.rs). Ocaso installs the one you pick, points it
// at the port you play and opens its own launcher, where the server list is.

type Msg = { tone: "ok" | "error" | "info" | "warn"; text: string } | null;

const ABOUT: Record<string, string> = {
  vimp: t("Servidores dedicados al estilo de FiveM: chat de texto y de voz, lista de jugadores, coches compartidos y modos que pone cada servidor (rol, carreras, libre)."),
  americasm: t("Multijugador escrito en Rust con su propio launcher: servidores de la comunidad, favoritos, red local y servidores con lista blanca. Tus ajustes gráficos pasan solos al online."),
};

const samePath = (a: string, b: string) => a.replace(/[\\/]+$/, "").toLowerCase() === b.replace(/[\\/]+$/, "").toLowerCase();

export function Online({ ov, refresh }: { ov: Overview; refresh: () => void }) {
  const running = !!ov.running_pid;
  const [data, setData] = useState<OnlineState | null>(null);
  const [name, setName] = useState(ov.config.online_name ?? "");
  const [busy, setBusy] = useState<string | null>(null);
  const [progress, setProgress] = useState<OnlineProgress | null>(null);
  const [msg, setMsg] = useState<Msg>(null);
  const [saved, setSaved] = useState(false);
  // Typed and not saved yet: a reload (after installing or opening) must not wipe it.
  const editing = useRef(false);

  const load = () => api.onlineState().then((s) => { setData(s); if (!editing.current) setName(s.name); }).catch((e) => setMsg({ tone: "error", text: t(errText(e)) }));
  useEffect(() => { load(); }, []);
  useEffect(() => {
    if (!busy?.startsWith("install-")) return;
    const un = listen<OnlineProgress>("online-progress", (e) => setProgress(e.payload)).catch(() => () => undefined);
    return () => { setProgress(null); un.then((f) => f()); };
  }, [busy]);

  const run = async (key: string, f: () => Promise<string>) => {
    setBusy(key);
    setMsg(null);
    try {
      setMsg({ tone: "ok", text: t(await f()) });
      await load();
      refresh();
    } catch (e) {
      setMsg({ tone: "error", text: t(errText(e)) });
    } finally {
      setBusy(null);
    }
  };

  const saveName = () => {
    if (name.trim() === (data?.name ?? "")) { editing.current = false; return; }
    api.onlineSetName(name).then((n) => {
      editing.current = false;
      setName(n);
      setData((d) => (d ? { ...d, name: n } : d));
      setSaved(true);
    }).catch((e) => setMsg({ tone: "error", text: t(errText(e)) }));
  };

  const card = (m: OnlineMod) => {
    const installing = busy === `install-${m.id}`;
    const pct = progress && progress.id === m.id && progress.total ? (progress.done / progress.total) * 100 : 0;
    const elsewhere = m.pointed_at && ov.config.larp_root && !samePath(m.pointed_at, ov.config.larp_root);
    return (
      <article key={m.id} className="card stack" aria-labelledby={`on-${m.id}`}>
        <span className="card__title" id={`on-${m.id}`}>{m.name}</span>
        <span className="card__line">{ABOUT[m.id]}</span>
        <span className="card__line"><strong>{t("Hasta {n} jugadores por servidor de serie; cada servidor puede poner más.", { n: m.players })}</strong></span>
        <span className="card__meta">
          {t("de {author}", { author: m.author })} · {m.license} · {m.installed ? (m.version ? t("instalado ({v}), se actualiza solo", { v: m.version }) : t("instalado, se actualiza solo")) : m.latest ? t("última versión: {v}", { v: m.latest }) : t(m.latest_error)}
        </span>
        {elsewhere ? <span className="card__meta">{t("Ahora juega con otra carpeta ({dir}): al abrirlo desde aquí pasa a tu {port}.", { dir: m.pointed_at, port: ov.port_name })}</span> : null}
        {installing ? (
          <div className="progress" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(pct)} aria-label={t("descargando {name}", { name: m.name })}>
            <div className="progress__bar" style={{ transform: `scaleX(${pct / 100})` }} />
            <span className="progress__label">{t("descargando")} {progress?.total ? `${fmtMB(progress.done)} / ${fmtMB(progress.total)}` : ""}</span>
          </div>
        ) : null}
        <div className="card__actions">
          {m.installed ? (
            <Button kind="primary" onClick={() => run(`open-${m.id}`, () => api.onlineOpen(m.id))} busy={busy === `open-${m.id}`} disabled={running || busy !== null || !ov.root_ok}>
              {t("jugar online con {name}", { name: m.name })}
            </Button>
          ) : (
            <Button kind="primary" onClick={() => run(`install-${m.id}`, () => api.onlineInstall(m.id))} busy={installing} disabled={busy !== null || !m.latest}>
              {t("instalar {name}", { name: m.name })}
            </Button>
          )}
          <Button kind="quiet" onClick={() => openUrl(m.page).catch((e) => setMsg({ tone: "error", text: t(errText(e)) }))}>{t("ver en GitHub")}</Button>
        </div>
      </article>
    );
  };

  return (
    <div className="page">
      <PageHead title="online" line={t("Juega con más gente en servidores de la comunidad. Hay dos multijugador: instala el que quieras (o los dos) y elige servidor en su launcher.")} />
      {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}
      {!ov.root_ok ? <Notice tone="warn">{t("Primero elige con qué juegas en «ports»: el online usa ese port.")}</Notice> : null}
      {running ? <Notice tone="info">{t("El juego está abierto: ciérralo para abrir el online desde aquí.")}</Notice> : null}
      {data?.trainer_beside ? <Notice tone="warn">{t("{name} es un menú de trucos y se cargaría en el online: quítalo en «tienda» para jugar con otros.", { name: data.trainer_beside })}</Notice> : null}

      <section className="group" aria-labelledby="name-h">
        <h2 id="name-h">{t("tu nombre")}</h2>
        <div className="row">
          <label className="field__label" htmlFor="online-name">{t("Cómo te ven los demás en VI:MP (AmericasM usa tu cuenta de su launcher)")}</label>
          <input id="online-name" className="input" style={{ maxWidth: "18rem" }} value={name} maxLength={24} placeholder={t("el de Windows")} onChange={(e) => { editing.current = true; setSaved(false); setName(e.target.value); }} onBlur={saveName}
            onKeyDown={(e) => { if (e.key === "Enter") saveName(); }} />
          {saved ? <span className="muted" role="status">{t("nombre guardado")}</span> : null}
        </div>
      </section>

      <section className="group" aria-labelledby="mods-h">
        <h2 id="mods-h">{t("elige multijugador")}</h2>
        {data ? <div className="choice">{data.mods.map(card)}</div> : <Skeleton rows={3} />}
      </section>

      <section className="group" aria-labelledby="how-h">
        <h2 id="how-h">{t("cómo funciona")}</h2>
        <ol className="steps">
          <li><span><strong>{t("Ocaso lo prepara")}</strong> {t("con tu {port}: le dice la carpeta del juego y le pasa tu caché de sombreadores, así no se vuelve a compilar.", { port: ov.port_name || "port" })}</span></li>
          <li><span><strong>{t("Tus mods del online")}</strong> {data?.online_mods.length ? t("entran contigo: {mods}.", { mods: data.online_mods.join(", ") }) : t("son los que marques para «online» en «mods»; ahora ninguno.")} {t("Los menús de trucos nunca entran.")}</span></li>
          <li><span><strong>{t("Eliges servidor en su launcher")}</strong> {t("y pulsas conectar. La primera vez puede pedirte algún paso suyo.")}</span></li>
          <li><span><strong>{t("Tus partidas no se tocan:")}</strong> {t("el online juega con una carpeta de datos aparte.")}</span></li>
        </ol>
        <p className="muted">{t("No se pueden usar los dos a la vez en la misma partida. VI:MP aún no está firmado: si Windows dice «Windows protegió tu PC», pulsa «Más información» y «Ejecutar de todas formas».")}</p>
        <p className="muted">{t("El co-op de dos jugadores que había antes ya no está: estos dos lo sustituyen.")}</p>
      </section>
    </div>
  );
}
