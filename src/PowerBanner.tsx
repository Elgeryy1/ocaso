import { useEffect, useState } from "react";
import { errText, PowerLimits, tuneApi } from "./api";
import { t } from "./i18n";
import { Button, Notice } from "./ui";

// The limited-power warning (src-tauri/src/power.rs): battery saver, Windows' power mode, the
// plan's processor limits and the NVIDIA card's power limit. Ocaso changes none of them: the
// button opens Windows' own power settings, and «jugar igual» hides it until something changes.

const HIDDEN = "ocaso-energia-oculto";

/** What was hidden: the warnings as they were, so a new one shows again. */
const signature = (l: PowerLimits) => l.findings.filter((f) => f.level === "warn").map((f) => f.code + ":" + f.text).join("|");

/** No props: mounted by the play pages. Shows nothing when the machine is not held back. */
export function PowerBanner() {
  const [limits, setLimits] = useState<PowerLimits | null>(null);
  const [hidden, setHidden] = useState(() => sessionStorage.getItem(HIDDEN) ?? "");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let live = true;
    const load = () => tuneApi.powerLimits().then((l) => { if (live) setLimits(l); }).catch(() => undefined);
    load();
    // Back from Windows' settings: read again.
    const onFocus = () => load();
    window.addEventListener("focus", onFocus);
    return () => { live = false; window.removeEventListener("focus", onFocus); };
  }, []);

  if (!limits?.limited) return null;
  const sig = signature(limits);
  if (hidden === sig) return null;
  const warns = limits.findings.filter((f) => f.level === "warn");
  const info = limits.findings.filter((f) => f.level === "info");

  async function open() {
    setError(null);
    try { await tuneApi.openPowerSettings(); } catch (e) { setError(t(errText(e))); }
  }
  function playAnyway() {
    sessionStorage.setItem(HIDDEN, sig);
    setHidden(sig);
  }

  return (
    <Notice tone="warn">
      <p><strong>{t(warns[0].text)}</strong></p>
      {warns.length > 1 ? (
        <ul>
          {warns.slice(1).map((f) => <li key={f.code}>{t(f.text)}</li>)}
        </ul>
      ) : null}
      <p>{t("Así el juego va con menos fps de los que puede dar tu equipo. Ocaso no cambia nada de esto por ti.")}</p>
      {info.map((f) => <p key={f.code} className="muted">{t(f.text)}</p>)}
      {error ? <p role="alert">{error}</p> : null}
      <div className="row">
        <Button kind="primary" onClick={open}>{t("Abrir ajustes de energía")}</Button>
        <Button kind="quiet" onClick={playAnyway}>{t("Jugar igual")}</Button>
      </div>
    </Notice>
  );
}
