import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { ask } from "../confirm";
import { api, CacheProgress, Check, errText, fmtInt, LogReport } from "../api";
import { LOCALE, t } from "../i18n";
import { Button, Notice, PageHead, Skeleton, useLoad } from "../ui";
import { VodkaShaders, VodkaWhy } from "./VodkaTools";

const STATUS: Record<Check["status"], string> = { ok: t("bien"), warn: t("revisar"), fail: t("fallo"), info: t("info") };

export function Diagnostics({ running }: { running: boolean }) {
  const [deep, setDeep] = useState(false);
  const checks = useLoad<Check[]>(() => api.diagnose(deep), [deep]);
  const log = useLoad<LogReport>(() => api.perfReport());
  const [msg, setMsg] = useState<{ tone: "ok" | "error" | "info"; text: string } | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [prog, setProg] = useState<CacheProgress | null>(null);

  useEffect(() => {
    const un = listen<CacheProgress>("cache-progress", (e) => setProg(e.payload)).catch(() => () => undefined);
    return () => { un.then((f) => f()); };
  }, []);

  const gb = (b: number) => `${(b / 1024 ** 3).toLocaleString(LOCALE, { maximumFractionDigits: 1 })} GB`;

  async function exportCache() {
    setMsg(null);
    const dest = await open({ directory: true, multiple: false, title: t("Carpeta donde exportar la caché (un USB, por ejemplo)") });
    if (!dest || Array.isArray(dest)) return;
    setBusy("export");
    setProg(null);
    try {
      const out = await api.cacheExport(dest);
      setMsg({ tone: "ok", text: t("Caché exportada en {out}. Pásala al otro PC e impórtala desde su Ocaso, en diagnóstico. Tu caché no se ha tocado.", { out }) });
    } catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); }
    finally { setBusy(null); setProg(null); }
  }

  async function importCache() {
    setMsg(null);
    const folder = await open({ directory: true, multiple: false, title: t("Carpeta de una caché exportada con Ocaso") });
    if (!folder || Array.isArray(folder)) return;
    try {
      const pv = await api.cacheInspect(folder);
      const m = pv.manifest;
      if (pv.refused) { setMsg({ tone: "error", text: t("No se importa: {why}.", { why: t(pv.refused) }) }); return; }
      const vodka = (m as typeof m & { port?: string }).port === "vodka";
      const pipes = !m.parts.includes("pipelines") ? t("no trae pipelines")
        : !pv.same_driver ? t("no se importan: son del driver {theirs} y aquí tienes el {mine}", { theirs: m.driver, mine: pv.my_driver })
        : pv.has_pipelines ? t("ya tienes los tuyos y no se tocan")
        : t("se importan ({n} compilados en su PC)", { n: fmtInt(m.pipelines_listed) });
      const ok = await ask(
        vodka
          ? t("Caché de VODKA de {gpu}, driver {driver}, formato {build}: {files} archivos, {size}, exportada el {date}.\n\nCoincide con este PC: misma gráfica y el formato que lee tu VODKA.\n\nShaders: se añaden los que te falten y estén enteros; los que ya tienes no se tocan.\nPipelines: {pipes}.\n\nNo se borra ni se sobrescribe nada de tu caché.",
            { gpu: m.gpu, driver: m.driver, build: m.larp_build.replace(/^VODKA /, ""), files: fmtInt(m.files), size: gb(m.bytes), date: m.created, pipes })
          : t("Caché de {gpu}, driver {driver}, {build}: {files} archivos, {size}, exportada el {date}.\n\nCoincide con este PC: misma gráfica y misma versión de LarpCity.\n\nShaders: se añaden los que te falten; los que ya tienes no se tocan.\nPipelines: {pipes}.\n\nNo se borra ni se sobrescribe nada de tu caché.",
          { gpu: m.gpu, driver: m.driver, build: m.larp_build, files: fmtInt(m.files), size: gb(m.bytes), date: m.created, pipes }),
        { title: t("Importar caché de shaders"), kind: "info", okLabel: t("importar"), cancelLabel: t("cancelar") },
      );
      if (!ok) return;
      setBusy("import");
      setProg(null);
      const r = await api.cacheImport(folder);
      setMsg({ tone: "ok", text: t("Caché importada: {r}.", { r: t(r) }) });
      checks.reload();
    } catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); }
    finally { setBusy(null); setProg(null); }
  }

  async function run(action: string) {
    setMsg(null);
    try {
      if (action === "nv_profile") {
        await api.nvProfile();
        setMsg({ tone: "info", text: t("Windows pedirá permiso de administrador para larp.exe nv-profile --mb 2048. Cuando termine, vuelve a comprobar tras jugar una partida.") });
      } else if (action === "open_logs") await api.openFolder("logs");
      else if (action === "open_root") await api.openFolder("root");
      else if (action === "processes") window.location.hash = "rendimiento";
      else if (action === "count_pipelines") setDeep(true);
    } catch (e) {
      setMsg({ tone: "error", text: t(errText(e)) });
    }
  }

  async function zip() {
    setBusy("zip");
    try { const out = await api.zipLogs(); setMsg({ tone: "ok", text: out ? t(out) : t("ZIP creado en logs.") }); await api.openFolder("logs"); }
    catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); }
    finally { setBusy(null); }
  }

  const ACTION_LABEL: Record<string, string> = {
    nv_profile: t("subir a 2048 MiB"), open_logs: t("abrir logs"), open_root: t("abrir carpeta"), processes: t("ver procesos"), count_pipelines: t("contar pipelines"),
  };

  return (
    <div className="page">
      <PageHead
        title={t("diagnóstico")}
        line={t("Comprobaciones sobre tu instalación y el último log. Comprobar no cambia ningún archivo.")}
        actions={
          <div className="row">
            <Button kind="quiet" onClick={() => { checks.reload(); log.reload(); }}>{t("volver a comprobar")}</Button>
            <Button onClick={zip} busy={busy === "zip"}>{t("zip de logs para un aviso")}</Button>
          </div>
        }
      />
      {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}
      {checks.error ? <Notice tone="error">{t(checks.error)}</Notice> : null}
      {checks.loading && !checks.data ? <Skeleton rows={7} /> : null}
      {checks.data ? (
        <ul className="checks">
          {checks.data.map((c) => (
            <li key={c.id} className={`check check--${c.status}`}>
              <span className="check__status">{STATUS[c.status]}</span>
              <div className="check__body">
                <h2 className="check__title">{t(c.title)}</h2>
                <p>{t(c.detail)}</p>
              </div>
              {c.action && !(c.action === "count_pipelines" && deep) ? (
                <Button kind="quiet" onClick={() => run(c.action!)} busy={checks.loading && c.action === "count_pipelines"}>{ACTION_LABEL[c.action] ?? t(c.action)}</Button>
              ) : <span />}
            </li>
          ))}
        </ul>
      ) : null}

      <VodkaShaders running={running} />
      <VodkaWhy />

      <section className="group" aria-labelledby="dg-cache">
        <h2 id="dg-cache">{t("pasar la caché de shaders a otro PC")}</h2>
        <p className="group__line">
          {t("Para un amigo con la misma gráfica y la misma versión de LarpCity: se ahorra casi toda la compilación del primer arranque. Exportar solo lee tu caché.")}
          {" "}
          {t("Importar comprueba antes la versión, el modelo de gráfica y el driver, y no borra ni sobrescribe nada.")}
          {" "}
          {t("La caché de VODKA solo pasa a otro VODKA que lea su mismo formato, y nunca se mezcla con la de LarpCity.")}
        </p>
        <div className="row">
          <Button onClick={exportCache} busy={busy === "export"} disabled={busy !== null || running}>{t("exportar a una carpeta")}</Button>
          <Button kind="quiet" onClick={importCache} busy={busy === "import"} disabled={busy !== null || running}>{t("importar desde una carpeta")}</Button>
        </div>
        {running ? <p className="field__hint">{t("Cierra el juego para exportar o importar.")}</p> : null}
        {busy && prog && prog.total > 0 ? (
          <p className="field__hint" role="status">{prog.phase === "exportar" ? t("Exportando: {done} de {total}", { done: gb(prog.done), total: gb(prog.total) }) : t("Importando: {done} de {total}", { done: gb(prog.done), total: gb(prog.total) })}</p>
        ) : busy === "export" || busy === "import" ? <p className="field__hint" role="status">{t("Preparando la copia…")}</p> : null}
      </section>

      <section className="group" aria-labelledby="dg-log">
        <h2 id="dg-log">{t("avisos del último log")}</h2>
        {log.data && !log.data.found ? <p className="muted">{t("Sin log todavía.")}</p> : null}
        {log.data?.found && log.data.warnings.length + log.data.errors.length === 0 ? <p className="muted">{t("Ningún aviso ni error en la última partida.")}</p> : null}
        {log.data?.found && log.data.warnings.length + log.data.errors.length > 0 ? (
          <pre className="logbox" tabIndex={0} aria-label={t("Avisos y errores del log")}>{[...log.data.errors, ...log.data.warnings].slice(-40).join("\n")}</pre>
        ) : null}
        {log.data?.found ? (
          <details className="disclosure">
            <summary>{t("últimas líneas del log")}</summary>
            <pre className="logbox" tabIndex={0}>{log.data.last_lines.join("\n")}</pre>
          </details>
        ) : null}
      </section>
    </div>
  );
}
