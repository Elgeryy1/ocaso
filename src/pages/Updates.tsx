import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { ask } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, errText, fmtMB, Overview, UpdateInfo } from "../api";
import { Button, Notice, PageHead, Readout } from "../ui";

export function Updates({ ov, refresh }: { ov: Overview; refresh: () => void }) {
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
    try { setInfo(await api.updateCheck()); } catch (e) { setMsg({ tone: "error", text: errText(e) }); } finally { setChecking(false); }
  }

  async function install() {
    if (!info?.asset) return;
    const ok = await ask(
      `Se descarga ${info.asset.name} (${fmtMB(info.asset.size)}) de las releases oficiales de LarpCity en GitHub, en una carpeta nueva junto a la actual. Después, el propio script de LarpCity copia tus partidas, ajustes, controles y la caché de shaders (copiada, no movida: tu carpeta actual queda intacta como vuelta atrás). Necesitas espacio libre para otra copia de la caché.`,
      { title: `Actualizar a ${info.latest}`, okLabel: "actualizar", cancelLabel: "cancelar" },
    );
    if (!ok) return;
    setInstalling(true);
    setMsg(null);
    try {
      const root = await api.updateInstall();
      setMsg({ tone: "ok", text: `Instalado en ${root}. Ocaso ya la usa como port; la anterior sigue como estaba.` });
      refresh();
      setInfo(null);
    } catch (e) {
      setMsg({ tone: "error", text: errText(e) });
    } finally {
      setInstalling(false);
    }
  }

  const pct = progress && progress.total ? Math.round((progress.done / progress.total) * 100) : 0;

  return (
    <div className="page">
      <PageHead
        title="actualizar LarpCity"
        line="Solo versiones estables publicadas en github.com/larpcity/larp. Nunca se instala encima de tu carpeta actual."
        actions={<Button kind="primary" onClick={check} busy={checking}>buscar actualización</Button>}
      />
      <dl className="readouts">
        <Readout label="instalada" value={ov.version || "desconocida"} />
        <Readout label="carpeta" value={ov.config.larp_root} />
        <Readout label="última publicada" value={info ? `${info.latest}${info.published ? `, ${info.published}` : ""}` : "sin comprobar"} />
      </dl>

      {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}

      {info && !info.newer ? <Notice tone="ok">Tienes la última versión estable ({info.latest}).</Notice> : null}

      {info?.newer ? (
        <section className="group" aria-labelledby="up-new">
          <h2 id="up-new">{info.title}</h2>
          <p className="group__line">
            {info.asset ? `Paquete: ${info.asset.name}, ${fmtMB(info.asset.size)}. ${info.sums ? "Se comprueba con su SHA256SUMS.txt." : "Esta versión no publica SHA-256."}` : "Esta versión no trae el zip FULL de Windows para NVIDIA: actualiza a mano desde GitHub."}
          </p>
          <pre className="logbox notes" tabIndex={0} aria-label="Notas de la versión">{info.notes || "Sin notas."}</pre>
          <div className="row">
            <Button kind="primary" onClick={install} busy={installing} disabled={running || !info.asset}>actualizar a {info.latest}</Button>
            <Button kind="quiet" onClick={() => openUrl(info.url)}>ver en GitHub</Button>
          </div>
          {running ? <p className="muted">Cierra el juego para actualizar.</p> : null}
          {installing && progress ? (
            <div className="progress" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct} aria-label={progress.stage}>
              <div className="progress__bar" style={{ transform: `scaleX(${pct / 100})` }} />
              <span className="progress__label">{progress.stage}, {pct}&nbsp;%</span>
            </div>
          ) : null}
        </section>
      ) : null}
    </div>
  );
}
