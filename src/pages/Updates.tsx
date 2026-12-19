import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { ask } from "../confirm";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, errText, fmtMB, Overview, Port, UpdateInfo } from "../api";
import { vodkaUpdateApi, VodkaCache, VodkaVersions } from "../api-vodka-update";
import { Button, Field, Notice, PageHead, Readout, Select, Skeleton } from "../ui";
import { t } from "../i18n";

export function Updates({ ov, refresh }: { ov: Overview; refresh: () => void }) {
  const active = ov.config.ports.find((p) => p.id === ov.config.active_port);
  if (active?.kind === "vodka") return <VodkaUpdates port={active} ov={ov} refresh={refresh} />;
  return <LarpUpdates ov={ov} refresh={refresh} />;
}

function cacheNotice(c: VodkaCache, target: string): { tone: "ok" | "warn" | "info"; text: string } {
  if (c.kind === "keeps") return { tone: "ok", text: t("La caché de shaders se conserva: según sus notas, {v} no obliga a reconstruirla.", { v: target }) };
  if (c.kind === "once") return { tone: "warn", text: t("La primera partida tras cambiar a {v} tardará más: según las notas de {tag}, los shaders se vuelven a traducir una vez. La caché no se borra.", { v: target, tag: c.tag }) };
  if (c.kind === "partial") return { tone: "info", text: t("La primera partida tras cambiar a {v} tardará algo más: según las notas de {tag}, solo se preparan los shaders que cambiaron. El resto de la caché se aprovecha.", { v: target, tag: c.tag }) };
  return { tone: "info", text: t("Las notas de {v} no dicen si hay que reconstruir la caché de shaders.", { v: target || "?" }) };
}

/** VODKA: installed and published versions, what changed, the cache, update, go back, undo. */
function VodkaUpdates({ port, ov, refresh }: { port: Port; ov: Overview; refresh: () => void }) {
  const [info, setInfo] = useState<VodkaVersions | null>(null);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState<"" | "install" | "back" | "undo">("");
  const [back, setBack] = useState("");
  const [progress, setProgress] = useState<{ done: number; total: number; stage: string } | null>(null);
  const [msg, setMsg] = useState<{ tone: "ok" | "error" | "info"; text: string } | null>(null);
  const running = !!ov.running_pid;

  useEffect(() => {
    const un = listen<[number, number, string]>("vodka-update-progress", (e) => {
      const [done, total, stage] = e.payload;
      setProgress({ done, total, stage });
    }).catch(() => () => undefined);
    return () => { un.then((f) => f()); };
  }, []);

  async function load() {
    setLoading(true);
    try {
      const v = await vodkaUpdateApi.versions(port.id);
      setInfo(v);
      setBack(v.older[0]?.tag ?? "");
    } catch (e) {
      setMsg({ tone: "error", text: t(errText(e)) });
    } finally {
      setLoading(false);
    }
  }
  useEffect(() => { load(); }, [port.id]); // eslint-disable-line react-hooks/exhaustive-deps

  async function move(tag: string, kind: "install" | "back") {
    const rel = [info?.latest, ...(info?.older ?? [])].find((r) => r?.tag === tag);
    if (!rel) return;
    const steps = kind === "install" ? info!.between : [];
    const cache = cacheNotice(kind === "install" ? info!.cache : { kind: "unknown", tag: "", quote: "" }, tag);
    const ok = await ask(
      t("Se descarga vodka-win64.zip de {v} ({size}) de las releases oficiales de VODKA ({from}) y se comprueba con su SHA256SUMS.txt antes de tocar nada. Solo se cambian vodka.exe, su launcher y shader-replace; tus partidas, settings.ini, controles, mods y la caché no se tocan. Lo que se sustituye queda en una carpeta «version-anterior» para poder deshacerlo.", { v: tag, size: fmtMB(rel.size), from: rel.from || "GitHub" })
        + (steps.length > 1 ? "\n\n" + t("Incluye los cambios de {n} versiones.", { n: steps.length }) : "")
        + "\n\n" + cache.text,
      { title: kind === "install" ? t("Actualizar VODKA a {v}", { v: tag }) : t("Volver a VODKA {v}", { v: tag }), okLabel: kind === "install" ? t("actualizar") : t("volver"), cancelLabel: t("cancelar") },
    );
    if (!ok) return;
    setBusy(kind);
    setMsg(null);
    setProgress(null);
    try {
      const line = await vodkaUpdateApi.installVersion(port.id, tag);
      setMsg({ tone: "ok", text: t(line) });
      refresh();
      await load();
    } catch (e) {
      setMsg({ tone: "error", text: t(errText(e)) });
    } finally {
      setBusy("");
    }
  }

  async function undo() {
    if (!info?.undo) return;
    const u = info.undo;
    const ok = await ask(
      t("Se deshace el cambio de {from} a {to} del {when}: vuelven los archivos guardados en {folder}, sin descargar nada. Tus partidas, ajustes y caché no se tocan.", { from: u.from || "?", to: u.to, when: u.when, folder: u.folder }),
      { title: t("Deshacer el último cambio de versión"), okLabel: t("deshacer"), cancelLabel: t("cancelar") },
    );
    if (!ok) return;
    setBusy("undo");
    setMsg(null);
    try {
      const line = await vodkaUpdateApi.undo(port.id);
      setMsg({ tone: "ok", text: t(line) });
      refresh();
      await load();
    } catch (e) {
      setMsg({ tone: "error", text: t(errText(e)) });
    } finally {
      setBusy("");
    }
  }

  const pct = progress && progress.total ? Math.round((progress.done / progress.total) * 100) : 0;
  const latest = info?.latest ?? null;
  const cache = info && latest ? cacheNotice(info.cache, latest.tag) : null;

  return (
    <div className="page">
      <PageHead
        title={t("actualizar VODKA")}
        line={t("Solo versiones estables de github.com/skuza-oss/vodka (o de su espejo oficial, git.gtahub.st/skuza/vodka, si GitHub falla), comprobadas con su SHA256SUMS.txt. Tus partidas, ajustes, controles, mods y caché no se tocan.")}
        actions={<Button kind="primary" onClick={load} busy={loading}>{t("buscar actualización")}</Button>}
      />
      <dl className="readouts">
        <Readout label={t("instalada")} value={info ? (info.installed || t("desconocida")) : "…"} />
        <Readout label={t("carpeta")} value={port.root} />
        <Readout label={t("última publicada")} value={latest ? `${latest.tag}${latest.published ? `, ${latest.published}` : ""}` : (loading ? "…" : t("sin comprobar"))} />
        <Readout label={t("descarga")} value={latest ? fmtMB(latest.size) : "…"} />
      </dl>

      {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}
      {info?.error ? <Notice tone="error">{t("No se pudieron leer las versiones de VODKA: {e}", { e: t(info.error) })}</Notice> : null}
      {info?.note ? <Notice tone="info">{t(info.note)}</Notice> : null}
      {info && !info.from_exe && info.installed ? <Notice tone="info">{t("No he podido leer la versión en vodka-launcher.exe: uso la que Ocaso apuntó al instalarlo.")}</Notice> : null}
      {loading && !info ? <Skeleton rows={4} /> : null}

      {busy && progress ? (
        <div className="progress" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct} aria-label={t(progress.stage)}>
          <div className="progress__bar" style={{ transform: `scaleX(${pct / 100})` }} />
          <span className="progress__label">{t(progress.stage)}{progress.total ? `, ${pct} %` : ""}</span>
        </div>
      ) : null}

      {info && latest && !info.newer ? <Notice tone="ok">{t("Tienes la última versión estable ({v}).", { v: latest.tag })}</Notice> : null}

      {info && latest && info.newer ? (
        <section className="group" aria-labelledby="vodka-new">
          <h2 id="vodka-new">{`VODKA ${info.installed || "?"} → ${latest.tag}`}</h2>
          <p className="group__line">
            {t("Paquete: vodka-win64.zip, {size}. Se comprueba con su SHA256SUMS.txt.", { size: fmtMB(latest.size) })}
          </p>
          {cache ? (
            <Notice tone={cache.tone}>
              {cache.text}
              {info.cache.quote ? <><br /><q lang="en">{info.cache.quote}</q></> : null}
            </Notice>
          ) : null}
          {info.between.map((r) => (
            <details key={r.tag} open={r.tag === latest.tag}>
              <summary>{r.title}{r.published ? ` · ${r.published}` : ""}</summary>
              <pre className="logbox notes" tabIndex={0} lang="en" aria-label={t("Notas de {v}", { v: r.tag })}>{r.notes || t("Sin notas.")}</pre>
            </details>
          ))}
          <div className="row">
            <Button kind="primary" onClick={() => move(latest.tag, "install")} busy={busy === "install"} disabled={running || !!busy}>{t("actualizar a {v}", { v: latest.tag })}</Button>
            <Button kind="quiet" onClick={() => openUrl(latest.url).catch((e) => setMsg({ tone: "error", text: t(errText(e)) }))}>{t("ver su página")}</Button>
          </div>
          {info.installed && info.installed !== info.known && latest.tag !== info.known ? (
            <p className="muted">{t("Ocaso está preparado para VODKA {v}: las opciones nuevas de otras versiones no salen aquí.", { v: info.known })}</p>
          ) : null}
        </section>
      ) : null}

      {info && (info.older.length > 0 || info.undo) ? (
        <section className="group" aria-labelledby="vodka-back">
          <h2 id="vodka-back">{t("volver atrás")}</h2>
          {info.undo ? (
            <>
              <p className="group__line">{t("Último cambio: de {from} a {to}, el {when}. Se puede deshacer sin descargar nada.", { from: info.undo.from || "?", to: info.undo.to, when: info.undo.when })}</p>
              <div className="row">
                <Button onClick={undo} busy={busy === "undo"} disabled={running || !!busy}>{t("deshacer el último cambio")}</Button>
              </div>
            </>
          ) : null}
          {info.older.length > 0 ? (
            <>
              <Field label={t("otra versión anterior")} htmlFor="vodka-older" hint={t("Se descarga de su página oficial y se comprueba igual que una actualización. VODKA solo deja volver hasta la v0.4.15. Si la versión es vieja, algunos ajustes de Ocaso no harán nada.")}>
                <Select id="vodka-older" value={back} options={info.older.map((r) => r.tag)} onChange={setBack} disabled={!!busy}
                  labels={(v) => { const r = info.older.find((o) => o.tag === v); return r ? `${r.tag}${r.published ? ` · ${r.published}` : ""} · ${fmtMB(r.size)}` : v; }} />
              </Field>
              <div className="row">
                <Button onClick={() => move(back, "back")} busy={busy === "back"} disabled={running || !!busy || !back}>{t("volver a {v}", { v: back || "…" })}</Button>
              </div>
            </>
          ) : null}
        </section>
      ) : null}

      {running ? <p className="muted">{t("Cierra el juego para cambiar de versión.")}</p> : null}
    </div>
  );
}

function LarpUpdates({ ov, refresh }: { ov: Overview; refresh: () => void }) {
  const [info, setInfo] = useState<UpdateInfo | null>(null);
  const [checking, setChecking] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [progress, setProgress] = useState<{ done: number; total: number; stage: string } | null>(null);
  const [msg, setMsg] = useState<{ tone: "ok" | "error" | "info"; text: string } | null>(null);
  const running = !!ov.running_pid;

  useEffect(() => {
    const un = listen<[number, number, string]>("update-progress", (e) => {
      const [done, total, stage] = e.payload;
      setProgress({ done, total, stage });
    }).catch(() => () => undefined);
    return () => { un.then((f) => f()); };
  }, []);

  async function check() {
    setChecking(true);
    setMsg(null);
    try { setInfo(await api.updateCheck()); } catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); } finally { setChecking(false); }
  }

  async function install() {
    if (!info?.asset) return;
    const ok = await ask(
      t("Se descarga {name} ({size}) de las releases oficiales de LarpCity ({forge}), en una carpeta nueva junto a la actual. Después, el propio script de LarpCity copia tus partidas, ajustes, controles y la caché de shaders (copiada, no movida: tu carpeta actual queda intacta como vuelta atrás). Necesitas espacio libre para otra copia de la caché.", { name: info.asset.name, size: fmtMB(info.asset.size), forge: info.forge || "git.larpcity.xyz" }),
      { title: t("Actualizar a {v}", { v: info.latest }), okLabel: t("actualizar"), cancelLabel: t("cancelar") },
    );
    if (!ok) return;
    setInstalling(true);
    setMsg(null);
    try {
      const root = await api.updateInstall();
      setMsg({ tone: "ok", text: t("Instalado en {root}. Ocaso ya la usa como port; la anterior sigue como estaba.", { root }) });
      refresh();
      setInfo(null);
    } catch (e) {
      setMsg({ tone: "error", text: t(errText(e)) });
    } finally {
      setInstalling(false);
    }
  }

  const pct = progress && progress.total ? Math.round((progress.done / progress.total) * 100) : 0;

  return (
    <div className="page">
      <PageHead
        title={t("actualizar LarpCity")}
        line={t("Solo versiones estables publicadas en git.larpcity.xyz/larpcity/larp (o en su copia de git.gtahub.st, si no responde). Nunca se instala encima de tu carpeta actual.")}
        actions={<Button kind="primary" onClick={check} busy={checking}>{t("buscar actualización")}</Button>}
      />
      <dl className="readouts">
        <Readout label={t("instalada")} value={ov.version || t("desconocida")} />
        <Readout label={t("carpeta")} value={ov.config.larp_root} />
        <Readout label={t("última publicada")} value={info ? `${info.latest}${info.published ? `, ${info.published}` : ""}` : t("sin comprobar")} />
      </dl>

      {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}

      {info?.note ? <Notice tone="info">{t(info.note)}</Notice> : null}
      {info && !info.newer ? <Notice tone="ok">{t("Tienes la última versión estable ({v}).", { v: info.latest })}</Notice> : null}

      {info?.newer ? (
        <section className="group" aria-labelledby="up-new">
          <h2 id="up-new">{t(info.title)}</h2>
          <p className="group__line">
            {info.asset ? t("Paquete: {name}, {size}. {check}", { name: info.asset.name, size: fmtMB(info.asset.size), check: info.sums ? t("Se comprueba con su SHA256SUMS.txt.") : t("Esta versión no publica SHA-256.") }) : t("Esta versión no trae el zip FULL de Windows para tu gráfica: actualiza a mano desde su página.")}
          </p>
          <pre className="logbox notes" tabIndex={0} aria-label={t("Notas de la versión")}>{info.notes || t("Sin notas.")}</pre>
          <div className="row">
            <Button kind="primary" onClick={install} busy={installing} disabled={running || !info.asset}>{t("actualizar a {v}", { v: info.latest })}</Button>
            <Button kind="quiet" onClick={() => openUrl(info.url).catch((e) => setMsg({ tone: "error", text: t(errText(e)) }))}>{t("ver su página")}</Button>
          </div>
          {running ? <p className="muted">{t("Cierra el juego para actualizar.")}</p> : null}
          {installing && progress ? (
            <div className="progress" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct} aria-label={t(progress.stage)}>
              <div className="progress__bar" style={{ transform: `scaleX(${pct / 100})` }} />
              <span className="progress__label">{t(progress.stage)}, {pct}&nbsp;%</span>
            </div>
          ) : null}
        </section>
      ) : null}
    </div>
  );
}
