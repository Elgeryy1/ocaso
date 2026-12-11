import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { ask } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, errText, fmtMB, Overview, UpdateInfo } from "../api";
import { Button, Notice, PageHead, Readout } from "../ui";
import { t } from "../i18n";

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
    try { setInfo(await api.updateCheck()); } catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); } finally { setChecking(false); }
  }

  async function install() {
    if (!info?.asset) return;
    const ok = await ask(
      t("Se descarga {name} ({size}) de las releases oficiales de LarpCity en GitHub, en una carpeta nueva junto a la actual. Después, el propio script de LarpCity copia tus partidas, ajustes, controles y la caché de shaders (copiada, no movida: tu carpeta actual queda intacta como vuelta atrás). Necesitas espacio libre para otra copia de la caché.", { name: info.asset.name, size: fmtMB(info.asset.size) }),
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
        line={t("Solo versiones estables publicadas en github.com/larpcity/larp. Nunca se instala encima de tu carpeta actual.")}
        actions={<Button kind="primary" onClick={check} busy={checking}>{t("buscar actualización")}</Button>}
      />
      <dl className="readouts">
        <Readout label={t("instalada")} value={ov.version || t("desconocida")} />
        <Readout label={t("carpeta")} value={ov.config.larp_root} />
        <Readout label={t("última publicada")} value={info ? `${info.latest}${info.published ? `, ${info.published}` : ""}` : t("sin comprobar")} />
      </dl>

      {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}

      {info && !info.newer ? <Notice tone="ok">{t("Tienes la última versión estable ({v}).", { v: info.latest })}</Notice> : null}

      {info?.newer ? (
        <section className="group" aria-labelledby="up-new">
          <h2 id="up-new">{t(info.title)}</h2>
          <p className="group__line">
            {info.asset ? t("Paquete: {name}, {size}. {check}", { name: info.asset.name, size: fmtMB(info.asset.size), check: info.sums ? t("Se comprueba con su SHA256SUMS.txt.") : t("Esta versión no publica SHA-256.") }) : t("Esta versión no trae el zip FULL de Windows para NVIDIA: actualiza a mano desde GitHub.")}
          </p>
          <pre className="logbox notes" tabIndex={0} aria-label={t("Notas de la versión")}>{info.notes || t("Sin notas.")}</pre>
          <div className="row">
            <Button kind="primary" onClick={install} busy={installing} disabled={running || !info.asset}>{t("actualizar a {v}", { v: info.latest })}</Button>
            <Button kind="quiet" onClick={() => openUrl(info.url)}>{t("ver en GitHub")}</Button>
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
