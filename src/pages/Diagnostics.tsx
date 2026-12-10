import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { ask, open } from "@tauri-apps/plugin-dialog";
import { api, CacheProgress, Check, errText, fmtInt, LogReport } from "../api";
import { Button, Notice, PageHead, Skeleton, useLoad } from "../ui";

const STATUS: Record<Check["status"], string> = { ok: "bien", warn: "revisar", fail: "fallo", info: "info" };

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

  const gb = (b: number) => `${(b / 1024 ** 3).toLocaleString("es-ES", { maximumFractionDigits: 1 })} GB`;

  async function exportCache() {
    setMsg(null);
    const dest = await open({ directory: true, multiple: false, title: "Carpeta donde exportar la caché (un USB, por ejemplo)" });
    if (!dest || Array.isArray(dest)) return;
    setBusy("export");
    setProg(null);
    try {
      const out = await api.cacheExport(dest);
      setMsg({ tone: "ok", text: `Caché exportada en ${out}. Pásala al otro PC e impórtala desde su Ocaso, en diagnóstico. Tu caché no se ha tocado.` });
    } catch (e) { setMsg({ tone: "error", text: errText(e) }); }
    finally { setBusy(null); setProg(null); }
  }

  async function importCache() {
    setMsg(null);
    const folder = await open({ directory: true, multiple: false, title: "Carpeta de una caché exportada con Ocaso" });
    if (!folder || Array.isArray(folder)) return;
    try {
      const pv = await api.cacheInspect(folder);
      const m = pv.manifest;
      if (pv.refused) { setMsg({ tone: "error", text: `No se importa: ${pv.refused}.` }); return; }
      const pipes = !m.parts.includes("pipelines") ? "no trae pipelines"
        : !pv.same_driver ? `no se importan: son del driver ${m.driver} y aquí tienes el ${pv.my_driver}`
        : pv.has_pipelines ? "ya tienes los tuyos y no se tocan"
        : `se importan (${fmtInt(m.pipelines_listed)} compilados en su PC)`;
      const ok = await ask(
        `Caché de ${m.gpu}, driver ${m.driver}, ${m.larp_build}: ${fmtInt(m.files)} archivos, ${gb(m.bytes)}, exportada el ${m.created}.\n\nCoincide con este PC: misma gráfica y misma versión de LarpCity.\n\nShaders: se añaden los que te falten; los que ya tienes no se tocan.\nPipelines: ${pipes}.\n\nNo se borra ni se sobrescribe nada de tu caché.`,
        { title: "Importar caché de shaders", kind: "info", okLabel: "importar", cancelLabel: "cancelar" },
      );
      if (!ok) return;
      setBusy("import");
      setProg(null);
      const r = await api.cacheImport(folder);
      setMsg({ tone: "ok", text: `Caché importada: ${r}.` });
      checks.reload();
    } catch (e) { setMsg({ tone: "error", text: errText(e) }); }
    finally { setBusy(null); setProg(null); }
  }

  async function run(action: string) {
    setMsg(null);
    try {
      if (action === "nv_profile") {
        await api.nvProfile();
        setMsg({ tone: "info", text: "Windows pedirá permiso de administrador para larp.exe nv-profile --mb 2048. Cuando termine, vuelve a comprobar tras jugar una partida." });
      } else if (action === "open_logs") await api.openFolder("logs");
      else if (action === "open_root") await api.openFolder("root");
      else if (action === "processes") window.location.hash = "rendimiento";
      else if (action === "count_pipelines") setDeep(true);
    } catch (e) {
      setMsg({ tone: "error", text: errText(e) });
    }
  }

  async function zip() {
    setBusy("zip");
    try { const out = await api.zipLogs(); setMsg({ tone: "ok", text: out || "ZIP creado en logs." }); await api.openFolder("logs"); }
    catch (e) { setMsg({ tone: "error", text: errText(e) }); }
    finally { setBusy(null); }
  }

  const ACTION_LABEL: Record<string, string> = {
    nv_profile: "subir a 2048 MiB", open_logs: "abrir logs", open_root: "abrir carpeta", processes: "ver procesos", count_pipelines: "contar pipelines",
  };

  return (
    <div className="page">
      <PageHead
        title="diagnóstico"
        line="Comprobaciones sobre tu instalación y el último log. Comprobar no cambia ningún archivo."
        actions={
          <div className="row">
            <Button kind="quiet" onClick={() => { checks.reload(); log.reload(); }}>volver a comprobar</Button>
            <Button onClick={zip} busy={busy === "zip"}>zip de logs para un aviso</Button>
          </div>
        }
      />
      {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}
      {checks.error ? <Notice tone="error">{checks.error}</Notice> : null}
      {checks.loading && !checks.data ? <Skeleton rows={7} /> : null}
      {checks.data ? (
        <ul className="checks">
          {checks.data.map((c) => (
            <li key={c.id} className={`check check--${c.status}`}>
              <span className="check__status">{STATUS[c.status]}</span>
              <div className="check__body">
                <h2 className="check__title">{c.title}</h2>
                <p>{c.detail}</p>
              </div>
              {c.action && !(c.action === "count_pipelines" && deep) ? (
                <Button kind="quiet" onClick={() => run(c.action!)} busy={checks.loading && c.action === "count_pipelines"}>{ACTION_LABEL[c.action] ?? c.action}</Button>
              ) : <span />}
            </li>
          ))}
        </ul>
      ) : null}

      <section className="group" aria-labelledby="dg-cache">
        <h2 id="dg-cache">pasar la caché de shaders a otro PC</h2>
        <p className="group__line">
          Para un amigo con la misma gráfica y la misma versión de LarpCity: se ahorra casi toda la compilación del primer arranque. Exportar solo lee tu caché.
          Importar comprueba antes la versión, el modelo de gráfica y el driver, y no borra ni sobrescribe nada.
        </p>
        <div className="row">
          <Button onClick={exportCache} busy={busy === "export"} disabled={busy !== null || running}>exportar a una carpeta</Button>
          <Button kind="quiet" onClick={importCache} busy={busy === "import"} disabled={busy !== null || running}>importar desde una carpeta</Button>
        </div>
        {running ? <p className="field__hint">Cierra el juego para exportar o importar.</p> : null}
        {busy && prog && prog.total > 0 ? (
          <p className="field__hint" role="status">{prog.phase === "exportar" ? "Exportando" : "Importando"}: {gb(prog.done)} de {gb(prog.total)}</p>
        ) : busy === "export" || busy === "import" ? <p className="field__hint" role="status">Preparando la copia…</p> : null}
      </section>

      <section className="group" aria-labelledby="dg-log">
        <h2 id="dg-log">avisos del último log</h2>
        {log.data && !log.data.found ? <p className="muted">Sin log todavía.</p> : null}
        {log.data?.found && log.data.warnings.length + log.data.errors.length === 0 ? <p className="muted">Ningún aviso ni error en la última partida.</p> : null}
        {log.data?.found && log.data.warnings.length + log.data.errors.length > 0 ? (
          <pre className="logbox" tabIndex={0} aria-label="Avisos y errores del log">{[...log.data.errors, ...log.data.warnings].slice(-40).join("\n")}</pre>
        ) : null}
        {log.data?.found ? (
          <details className="disclosure">
            <summary>últimas líneas del log</summary>
            <pre className="logbox" tabIndex={0}>{log.data.last_lines.join("\n")}</pre>
          </details>
        ) : null}
      </section>
    </div>
  );
}
