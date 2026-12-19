import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { errText, fmtInt, fmtStamp, TuneApplied, TuneChange, TuneMode, TuneView, tuneApi } from "./api";
import { t } from "./i18n";
import { label, valueLabel } from "./labels";
import { Button, Notice, Segmented } from "./ui";

// The adjustment after each game (src-tauri/src/autotune.rs). After a game of 10 minutes or more
// Ocaso reads the log: fps, frame times, hitches, VODKA's memory and its alerts. When two games in
// a row with the same settings say the same thing, it proposes one step (or, in «automático», takes
// it). Every step can be undone, and what the player changed by hand is never touched.

const DIAGNOSIS: Record<string, string> = {
  vram: t("falta memoria de vídeo"),
  shaders: t("los shaders aún se estaban compilando"),
  cpu: t("limita el procesador"),
  gpu: t("limita la gráfica"),
  margen: t("sobra margen"),
  bien: t("todo en orden"),
  descartada: t("partida que no cuenta"),
};

const MODE_HINT: Record<TuneMode, string> = {
  proponer: t("Ocaso te propone el cambio y tú decides."),
  automatico: t("Ocaso aplica el cambio solo y te lo cuenta; puedes deshacerlo."),
  apagado: t("Ocaso no mira las partidas para proponer cambios."),
};

const changeText = (c: TuneChange) => t("{name} a {value}", { name: t(label(c.key)), value: t(valueLabel(c.to)) });
const changesText = (cs: TuneChange[]) => cs.map(changeText).join(", ");

/** No props: mounted by the play page. Shows nothing until it has something to say. */
export function AutotuneCard() {
  const [view, setView] = useState<TuneView | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [msg, setMsg] = useState<{ tone: "ok" | "error"; text: string } | null>(null);

  const load = () => { tuneApi.status().then(setView).catch(() => setView(null)); };
  useEffect(() => {
    load();
    const un = listen("autotune-proposal", () => load()).catch(() => () => undefined);
    return () => { un.then((f) => f()); };
  }, []);

  if (!view) return null;
  const p = view.pending;
  const lastApplied: TuneApplied | undefined = view.history.find((a) => !a.undone);

  async function run(id: string, f: () => Promise<string>) {
    setBusy(id);
    setMsg(null);
    try { setMsg({ tone: "ok", text: await f() }); }
    catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); }
    finally { setBusy(null); load(); }
  }

  const figures = p
    ? [
        t("{n} fps de media", { n: fmtInt(p.avg_fps) }),
        t("mínimos de {n}", { n: fmtInt(p.low_fps) }),
        p.hitches === 1 ? t("1 tirón") : t("{n} tirones", { n: fmtInt(p.hitches) }),
        p.vram_pct !== null ? t("VRAM al {n} %", { n: fmtInt(p.vram_pct) }) : null,
      ].filter(Boolean).join(", ")
    : "";

  return (
    <section className="card" aria-labelledby="autotune-h">
      <h3 className="card__title" id="autotune-h">{t("ajuste tras cada partida")}</h3>
      {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}

      {p ? (
        <>
          <p className="card__line">{figures}. {t("Diagnóstico: {d}.", { d: DIAGNOSIS[p.diagnosis] ?? p.diagnosis })}</p>
          {p.reason ? <p className="card__line muted">{t(p.reason)}</p> : null}
          <p className="card__line">
            {p.action === "preparar_shaders"
              ? t("Propuesta: prepara los shaders en «diagnóstico» antes de la próxima partida.")
              : t("Propuesta: {list}.", { list: changesText(p.changes) })}
          </p>
          <div className="card__actions row">
            {p.action !== "preparar_shaders" ? (
              <Button kind="primary" busy={busy === "apply"} disabled={busy !== null}
                onClick={() => run("apply", async () => { const a = await tuneApi.apply(p.id); return t("Aplicado: {list}. Se nota en la próxima partida.", { list: changesText(a.changes) }); })}>
                {t("aplicar")}
              </Button>
            ) : null}
            <Button kind="quiet" disabled={busy !== null} onClick={() => run("later", async () => { await tuneApi.dismiss(p.id, false); return t("Descartada. Si las próximas partidas dicen lo mismo, volverá a salir."); })}>{t("ahora no")}</Button>
            <Button kind="quiet" disabled={busy !== null} onClick={() => run("never", async () => { await tuneApi.dismiss(p.id, true); return t("No volveré a proponer cambios por «{d}».", { d: DIAGNOSIS[p.diagnosis] ?? p.diagnosis }); })}>{t("no proponer")}</Button>
          </div>
        </>
      ) : (
        <p className="card__line">
          {view.last
            ? t("Última partida: {d}. Sin propuestas pendientes.", { d: DIAGNOSIS[view.last] ?? view.last })
            : t("Tras cada partida de 10 minutos o más, Ocaso mira los fps, los tirones y la memoria de vídeo. Si dos partidas seguidas dicen lo mismo, te propone un cambio.")}
        </p>
      )}

      {lastApplied ? (
        <div className="row">
          <p className="card__line">
            {lastApplied.auto
              ? t("Aplicado solo el {when}: {list}.", { when: fmtStamp(lastApplied.when), list: changesText(lastApplied.changes) })
              : t("Aplicado el {when}: {list}.", { when: fmtStamp(lastApplied.when), list: changesText(lastApplied.changes) })}
          </p>
          <Button kind="quiet" busy={busy === "undo"} disabled={busy !== null}
            onClick={() => run("undo", async () => { const n = await tuneApi.undo(lastApplied.id); return n ? t("Deshecho: vuelven {n} valores de antes.", { n }) : t("Nada que deshacer: ya tenías otros valores."); })}>
            {t("deshacer")}
          </Button>
        </div>
      ) : null}

      <Segmented name="autotune-mode" labelledBy="autotune-h" value={view.mode} disabled={busy !== null}
        onChange={(v) => run("mode", async () => { await tuneApi.setMode(v as TuneMode); return MODE_HINT[v as TuneMode]; })}
        options={[{ value: "proponer", label: t("proponer") }, { value: "automatico", label: t("automático") }, { value: "apagado", label: t("apagado") }]} />
      <p className="field__hint">{MODE_HINT[view.mode]}</p>

      {view.muted.length ? (
        <p className="card__line muted">
          {t("Sin propuestas por: {list}.", { list: view.muted.map((d) => DIAGNOSIS[d] ?? d).join(", ") })}{" "}
          {view.muted.map((d) => (
            <Button key={d} kind="quiet" disabled={busy !== null} onClick={() => run("unmute", async () => { await tuneApi.unmute(d); return t("Vuelvo a proponer cambios por «{d}».", { d: DIAGNOSIS[d] ?? d }); })}>
              {t("volver a proponer: {d}", { d: DIAGNOSIS[d] ?? d })}
            </Button>
          ))}
        </p>
      ) : null}
    </section>
  );
}
