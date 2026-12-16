import { useCallback, useEffect, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { listen } from "@tauri-apps/api/event";
import { api, errText, OcasoRelease } from "./api";
import { Button } from "./ui";
import { t } from "./i18n";

// Ocaso updates itself from its GitHub releases, on the channel the player chose (estable or
// beta), and can install any published version (selfup.rs). Each installer is signed: one that is
// not the original is refused. The check is quiet: no network or a plain browser preview just
// means "no update".
const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export interface SelfUpdate {
  version: string;
  update: OcasoRelease | null;
  checking: boolean;
  /** True once a check has answered: only then can Ocaso say it is up to date. */
  checked: boolean;
  error: string | null;
  progress: { done: number; total: number } | null;
  /** The version being installed, "" when none. */
  installing: string;
  checkNow: () => Promise<void>;
  install: () => Promise<void>;
  installVersion: (v: string) => Promise<void>;
}

export function useSelfUpdate(auto: boolean): SelfUpdate {
  const [version, setVersion] = useState("");
  const [update, setUpdate] = useState<OcasoRelease | null>(null);
  const [checking, setChecking] = useState(false);
  const [checked, setChecked] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);
  const [installing, setInstalling] = useState("");

  const checkNow = useCallback(async () => {
    if (!inTauri) return;
    setChecking(true);
    setError(null);
    try {
      setUpdate(await api.ocasoCheck());
      setChecked(true);
    } catch (e) {
      setError(errText(e));
    } finally {
      setChecking(false);
    }
  }, []);

  useEffect(() => {
    if (!inTauri) { setVersion("2.1.10"); return; }
    getVersion().then(setVersion).catch(() => undefined);
    if (auto) {
      const t = window.setTimeout(() => { api.ocasoCheck().then((u) => { setUpdate(u); setChecked(true); }).catch(() => undefined); }, 4000);
      return () => window.clearTimeout(t);
    }
  }, [auto]);

  useEffect(() => {
    if (!installing) return;
    const un = listen<[number, number]>("ocaso-progress", (e) => setProgress({ done: e.payload[0], total: e.payload[1] })).catch(() => () => undefined);
    return () => { un.then((f) => f()); };
  }, [installing]);

  const installVersion = useCallback(async (v: string) => {
    setInstalling(v);
    setError(null);
    setProgress(null);
    try {
      // On success Ocaso closes and the chosen version opens: this never returns.
      await api.ocasoInstall(v);
    } catch (e) {
      setError(errText(e));
      setInstalling("");
    }
  }, []);

  const install = useCallback(async () => {
    if (update) await installVersion(update.version);
  }, [update, installVersion]);

  return { version, update, checking, checked, error, progress, installing, checkNow, install, installVersion };
}

/** The strip at the top of every page when a new Ocaso is out. */
export function UpdateBanner({ su, running }: { su: SelfUpdate; running: boolean }) {
  const [hidden, setHidden] = useState(false);
  if (!su.update || hidden) return null;
  const pct = su.progress && su.progress.total ? Math.round((su.progress.done / su.progress.total) * 100) : null;
  return (
    <div className="banner" role="status">
      <p>
        <strong>{t("Hay una versión nueva de Ocaso: {version}.", { version: su.update.version + (su.update.beta ? " (beta)" : "") })}</strong>{" "}
        {su.installing ? (pct !== null ? t("Descargando ({pct} %)… se reiniciará sola.", { pct }) : t("Descargando… se reiniciará sola.")) : running ? t("Se instala cuando cierres el juego.") : t("Tarda unos segundos y se vuelve a abrir sola.")}
        {su.error ? " " + t("No se pudo instalar: {err}", { err: t(su.error) }) : ""}
      </p>
      <div className="row">
        <Button kind="primary" onClick={su.install} busy={!!su.installing} disabled={running}>{t("actualizar ahora")}</Button>
        {!su.installing ? <Button kind="quiet" onClick={() => setHidden(true)}>{t("luego")}</Button> : null}
      </div>
    </div>
  );
}
