import { useCallback, useEffect, useState } from "react";
import { check, Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { getVersion } from "@tauri-apps/api/app";
import { errText } from "./api";
import { Button } from "./ui";

// Ocaso updates itself from its GitHub releases (latest.json, signed). The check is quiet: no
// network, no release or a plain browser preview just means "no update".
const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export interface SelfUpdate {
  version: string;
  update: Update | null;
  checking: boolean;
  error: string | null;
  progress: { done: number; total: number } | null;
  installing: boolean;
  checkNow: () => Promise<void>;
  install: () => Promise<void>;
}

export function useSelfUpdate(auto: boolean): SelfUpdate {
  const [version, setVersion] = useState("");
  const [update, setUpdate] = useState<Update | null>(null);
  const [checking, setChecking] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);
  const [installing, setInstalling] = useState(false);

  const checkNow = useCallback(async () => {
    if (!inTauri) return;
    setChecking(true);
    setError(null);
    try {
      setUpdate(await check());
    } catch (e) {
      setError(errText(e));
    } finally {
      setChecking(false);
    }
  }, []);

  useEffect(() => {
    if (!inTauri) { setVersion("2.0.0"); return; }
    getVersion().then(setVersion).catch(() => undefined);
    if (auto) {
      const t = window.setTimeout(() => { check().then(setUpdate).catch(() => undefined); }, 4000);
      return () => window.clearTimeout(t);
    }
  }, [auto]);

  const install = useCallback(async () => {
    if (!update) return;
    setInstalling(true);
    setError(null);
    let done = 0;
    let total = 0;
    try {
      await update.downloadAndInstall((ev) => {
        if (ev.event === "Started") { total = ev.data.contentLength ?? 0; setProgress({ done: 0, total }); }
        if (ev.event === "Progress") { done += ev.data.chunkLength; setProgress({ done, total }); }
      });
      await relaunch();
    } catch (e) {
      setError(errText(e));
      setInstalling(false);
    }
  }, [update]);

  return { version, update, checking, error, progress, installing, checkNow, install };
}

/** The strip at the top of every page when a new Ocaso is out. */
export function UpdateBanner({ su, running }: { su: SelfUpdate; running: boolean }) {
  const [hidden, setHidden] = useState(false);
  if (!su.update || hidden) return null;
  const pct = su.progress && su.progress.total ? Math.round((su.progress.done / su.progress.total) * 100) : null;
  return (
    <div className="banner" role="status">
      <p>
        <strong>Hay una versión nueva de Ocaso: {su.update.version}.</strong>{" "}
        {su.installing ? `Descargando${pct !== null ? ` (${pct} %)` : ""}… se reiniciará sola.` : running ? "Se instala cuando cierres el juego." : "Tarda unos segundos y se vuelve a abrir sola."}
        {su.error ? ` No se pudo instalar: ${su.error}` : ""}
      </p>
      <div className="row">
        <Button kind="primary" onClick={su.install} busy={su.installing} disabled={running}>actualizar ahora</Button>
        {!su.installing ? <Button kind="quiet" onClick={() => setHidden(true)}>luego</Button> : null}
      </div>
    </div>
  );
}
