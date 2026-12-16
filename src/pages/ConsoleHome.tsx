import { forwardRef, useEffect, useRef, useState } from "react";
import { api, errText, fmt1, Overview, ProfileKey, Slot } from "../api";
import { Button, Notice } from "../ui";
import { t } from "../i18n";

/** The console's home: big targets for a controller, Ocaso's sections one press away. */
export function ConsoleHome({ ov, refresh, openPower }: { ov: Overview; refresh: () => void; openPower: () => void }) {
  const running = !!ov.running_pid;
  const [slots, setSlots] = useState<Slot[] | null>(null);
  const [busy, setBusy] = useState<ProfileKey | null>(null);
  const [msg, setMsg] = useState<string | null>(null);
  const first = useRef<HTMLButtonElement>(null);

  useEffect(() => { api.listSlots("main").then(setSlots).catch(() => setSlots([])); }, [running]);
  // On arrival and whenever the game closes, focus goes back to the big tile.
  useEffect(() => {
    if (!running && (document.activeElement === document.body || !document.activeElement)) first.current?.focus({ preventScroll: true });
  }, [running]);
  useEffect(() => { first.current?.focus({ preventScroll: true }); }, []);

  const last = slots?.find((s) => s.kind === "partida");

  async function play(p: ProfileKey) {
    setBusy(p);
    setMsg(null);
    try { await api.play(p); refresh(); } catch (e) { setMsg(errText(e)); } finally { setBusy(null); }
  }

  const go = (hash: string) => () => { window.location.hash = hash; };

  return (
    <div className="console-home">
      <header className="console-home__head">
        <h1 tabIndex={-1}>{running ? t("en juego") : "gta vi"}</h1>
        <p className="lead">
          {running
            ? t("Cuando salgas del juego vuelves aquí.")
            : last ? <>{t("Último guardado: ")}<strong>{last.name || last.id}</strong>{t(", {date}.", { date: last.modified })}</> : t("Elige cómo quieres jugar.")}
        </p>
      </header>

      <div className="tiles" role="group" aria-label={t("Jugar")}>
        <Tile ref={first} big title={t("jugar historia")} line={ov.last_session ? t("Última sesión: {fps} fps de media", { fps: fmt1(ov.last_session.avg_fps) }) : t("Tu partida de siempre")}
          onClick={() => play("main")} busy={busy === "main"} disabled={running || busy !== null} />
        {ov.sandbox_ready ? (
          <Tile title="sandbox" line={t("Mods y dinero, sin tocar tu historia")} onClick={() => play("sandbox")} busy={busy === "sandbox"} disabled={running || busy !== null} />
        ) : null}
        <Tile title="online" line={t("Servidores de la comunidad")} onClick={go("online")} />
      </div>

      <div className="tiles tiles--small" role="group" aria-label={t("Secciones")}>
        <Tile title={t("partidas")} onClick={go("partidas")} />
        <Tile title={t("gráficos")} onClick={go("graficos")} />
        <Tile title={t("rendimiento")} onClick={go("rendimiento")} />
        <Tile title={t("mods")} onClick={go("mods")} />
        <Tile title={t("controles")} onClick={go("controles")} />
        <Tile title={t("apagar o salir")} onClick={openPower} />
      </div>

      {msg ? <Notice tone="error">{t(msg)}</Notice> : null}
      <p className="console-home__keys">
        <kbd>A</kbd> {t("elegir")} <kbd>B</kbd> {t("volver")} <kbd>LB</kbd> <kbd>RB</kbd> {t("secciones")} <kbd>Start</kbd> {t("apagar o salir")}
      </p>
    </div>
  );
}

const Tile = forwardRef<HTMLButtonElement, { title: string; line?: string; onClick: () => void; big?: boolean; busy?: boolean; disabled?: boolean }>(
  function Tile({ title, line, onClick, big, busy, disabled }, ref) {
    return (
      // The tile that is starting keeps the focus (aria-disabled), so the pad does not lose its place.
      <button ref={ref} type="button" className={`tile${big ? " tile--big" : ""}`} onClick={busy ? undefined : onClick} disabled={disabled && !busy}
        aria-disabled={busy || undefined} aria-busy={busy || undefined}>
        <span className="tile__title">{busy ? t("arrancando…") : title}</span>
        {line ? <span className="tile__line">{line}</span> : null}
      </button>
    );
  },
);

/** Shut down, restart or leave the console account. Its own dialog, so the pad can reach it. */
export function PowerMenu({ open, onClose, consoleMode }: { open: boolean; onClose: () => void; consoleMode: boolean }) {
  const ref = useRef<HTMLDialogElement>(null);
  const [confirm, setConfirm] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const actions = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const d = ref.current;
    if (!d) return;
    if (open && !d.open) { setConfirm(null); setErr(null); d.showModal(); }
    if (!open && d.open) d.close();
  }, [open]);

  // After the dialog opens. A fresh set of buttons for each step, focus on the safe one: a double press never confirms.
  useEffect(() => {
    if (!open) return;
    const btns = actions.current?.querySelectorAll<HTMLButtonElement>("button");
    if (!btns?.length) return;
    (confirm ? btns[btns.length - 1] : btns[0]).focus();
  }, [confirm, open]);

  const LABEL: Record<string, string> = {
    shutdown: t("apagar el ordenador"),
    restart: t("reiniciar el ordenador"),
    logoff: t("volver a Windows"),
  };

  async function run(action: string) {
    setErr(null);
    try {
      await api.power(action);
    } catch (e) { setErr(errText(e)); setConfirm(null); }
  }

  return (
    <dialog ref={ref} className="power" aria-labelledby="power-title" onClose={onClose}>
      <h2 id="power-title">{confirm ? t("¿{action}?", { action: LABEL[confirm] }) : t("apagar o salir")}</h2>
      {confirm ? (
        <div className="power__actions" key="confirm" ref={actions}>
          <Button kind="primary" onClick={() => run(confirm)}>{t("sí, {action}", { action: LABEL[confirm] })}</Button>
          <Button onClick={() => setConfirm(null)}>{t("no")}</Button>
        </div>
      ) : (
        <div className="power__actions" key="choose" ref={actions}>
          <Button onClick={() => setConfirm("shutdown")}>{t("apagar")}</Button>
          <Button onClick={() => setConfirm("restart")}>{t("reiniciar")}</Button>
          {consoleMode ? <Button onClick={() => setConfirm("logoff")}>{t("volver a Windows")}</Button> : null}
          <Button kind="quiet" onClick={onClose}>{t("cancelar")}</Button>
        </div>
      )}
      {consoleMode && !confirm ? (
        <p className="field__hint">{t("Volver a Windows cierra esta sesión de consola; entras en tu cuenta de siempre con tu PIN.")}</p>
      ) : null}
      {err ? <Notice tone="error">{t(err)}</Notice> : null}
    </dialog>
  );
}
