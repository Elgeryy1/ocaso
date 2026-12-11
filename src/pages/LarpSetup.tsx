import { useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";
import { api, errText, GameCheck, LarpSetupState } from "../api";
import { Button, Notice } from "../ui";
import { t } from "../i18n";

// LarpCity's own first setup, done from Ocaso: what configure.cmd and the admin PowerShell step
// of its guide do. 1) where the game is (game-dir.txt), checked the way LarpCity's guide describes
// a complete folder; 2) NVIDIA's shader heap for larp.exe, with Windows' own permission prompt.

const gb = (mb: number) => Math.round(mb / 1024);

export function LarpSetup({ id, activate, onChange, playButton = false }: { id: string | null; activate: boolean; onChange?: (s: LarpSetupState) => void; playButton?: boolean }) {
  const [s, setS] = useState<LarpSetupState | null>(null);
  const [choice, setChoice] = useState("");
  const [changing, setChanging] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [searched, setSearched] = useState(false);
  const [stage, setStage] = useState("");
  const report = useRef(onChange);
  report.current = onChange;

  const take = (n: LarpSetupState) => {
    setS(n);
    setChoice((c) => c || n.candidates.find((g) => g.ok)?.dir || "");
    report.current?.(n);
  };

  const run = async (what: string, f: () => Promise<LarpSetupState>) => {
    setBusy(what);
    setErr(null);
    try {
      take(await f());
      return true;
    } catch (e) {
      setErr(errText(e));
      return false;
    } finally {
      setBusy(null);
    }
  };

  useEffect(() => {
    if (busy !== "parts") return;
    const un = listen<[number, number, string]>("port-progress", (e) => {
      const [done, total, what] = e.payload;
      setStage(total ? `${t(what)}: ${Math.round((done / total) * 100)} %` : t(what));
    }).catch(() => () => undefined);
    return () => { setStage(""); un.then((f) => f()); };
  }, [busy]);

  const search = () => run("search", async () => { const n = await api.larpSetup(id, true); setSearched(true); return n; });

  useEffect(() => {
    run("load", () => api.larpSetup(id, false)).then(() => undefined);
  }, [id]);

  // Nothing known yet: look on the disks once, without being asked.
  useEffect(() => {
    if (s && !s.ready && !searched && !s.candidates.some((g) => g.ok) && busy === null) search();
  }, [s, searched, busy]);

  const useDir = async (dir: string) => {
    if (await run("game", () => api.larpSetupGame(id, dir, activate))) setChanging(false);
  };
  const pick = async () => {
    const dir = await open({ directory: true, title: t("La carpeta del juego (la que tiene game_scarlett_master.exe)") });
    if (typeof dir === "string") await useDir(dir);
  };

  if (!s) return err ? <Notice tone="error">{t(err)}</Notice> : <p className="muted">{t("Mirando cómo está…")}</p>;

  const askGame = !s.game?.ok || changing;
  const who = s.vodka ? "VODKA" : "LarpCity";
  const parts = s.parts_missing ?? [];
  const why = (g: GameCheck) => (g.ok ? t(g.notes[0] ?? "Completa: tiene el juego, sus archivos .rpf y sus gráficos.") : g.problems.map((x) => t(x)).join(". "));

  return (
    <div className="stack">
      <section className="stack" aria-labelledby={`setup-game-${s.id}`}>
        <h3 id={`setup-game-${s.id}`}>{t("1. Dónde está el juego")}</h3>
        {!askGame && s.game ? (
          <>
            <Notice tone="ok">{t("{who} usa el juego de {dir}.", { who, dir: s.game.dir })}</Notice>
            {s.game.notes.map((n) => <Notice key={n} tone="warn">{t(n)}</Notice>)}
            <div className="row"><Button kind="quiet" onClick={() => setChanging(true)}>{t("cambiar de carpeta")}</Button></div>
          </>
        ) : (
          <>
            <p className="muted">{t("La carpeta del juego de Xbox, la que tiene game_scarlett_master.exe. Ocaso no la modifica: solo le dice a {who} dónde está.", { who })}</p>
            {s.game && !s.game.ok ? <Notice tone="warn">{t("Ahora apunta a {dir}, que no vale: {problems}.", { dir: s.game.dir, problems: s.game.problems.map((x) => t(x)).join(". ") })}</Notice> : null}
            {s.candidates.length ? (
              <fieldset className="options" style={{ border: 0, padding: 0, margin: 0 }} disabled={busy !== null}>
                <legend className="visually-hidden">{t("Carpeta del juego")}</legend>
                {s.candidates.map((g) => (
                  <label key={g.dir} className="option">
                    <input type="radio" name={`game-${s.id}`} checked={choice === g.dir} disabled={!g.ok} onChange={() => setChoice(g.dir)} />
                    <span><span className="option__title">{g.dir}</span><span className="option__line">{why(g)}</span></span>
                  </label>
                ))}
              </fieldset>
            ) : busy === "search" ? null : searched ? (
              <Notice tone="warn">{t("No he encontrado el juego en tus discos. Si está en un disco externo, conéctalo y vuelve a buscar, o elige la carpeta tú.")}</Notice>
            ) : null}
            {busy === "search" ? <p className="muted" role="status">{t("Buscando el juego en tus discos…")}</p> : null}
            <div className="row">
              {choice ? <Button kind="primary" onClick={() => useDir(choice)} busy={busy === "game"} disabled={busy !== null && busy !== "game"}>{t("usar esta carpeta")}</Button> : null}
              <Button onClick={pick} disabled={busy !== null}>{t("elegir la carpeta yo")}</Button>
              <Button kind="quiet" onClick={search} busy={busy === "search"} disabled={busy !== null && busy !== "search"}>{t("buscar en mi PC")}</Button>
              {changing ? <Button kind="quiet" onClick={() => setChanging(false)}>{t("dejarla como estaba")}</Button> : null}
            </div>
          </>
        )}
      </section>

      {s.vodka ? (
        <section className="stack" aria-labelledby={`setup-parts-${s.id}`}>
          <h3 id={`setup-parts-${s.id}`}>{t("2. Lo que VODKA necesita")}</h3>
          {parts.length === 0 ? (
            <Notice tone="ok">{t("Tiene todo: Direct3D 12, SDL3, DLSS, FSR y Streamline, comprobados uno a uno.")}</Notice>
          ) : (
            <>
              <p className="muted">{t("Le falta: {parts}. Ocaso lo baja de Microsoft, NVIDIA, AMD y SDL y comprueba cada archivo antes de ponerlo (unos 200 MB).", { parts: parts.join(", ") })}</p>
              <div className="row">
                <Button kind="primary" onClick={() => run("parts", () => api.vodkaParts(s.id))} busy={busy === "parts"} disabled={busy !== null && busy !== "parts"}>{t("bajarlo")}</Button>
              </div>
              {busy === "parts" ? <p className="muted" role="status">{stage || t("Empezando la descarga…")}</p> : null}
            </>
          )}
          {!s.heap.nvidia ? <Notice tone="warn">{t("No veo una gráfica NVIDIA: VODKA está hecho para NVIDIA RTX y puede no arrancar.")}</Notice> : null}
        </section>
      ) : s.heap.nvidia ? (
        <section className="stack" aria-labelledby={`setup-heap-${s.id}`}>
          <h3 id={`setup-heap-${s.id}`}>{t("2. Memoria de shaders de NVIDIA")}</h3>
          {s.heap.ok ? (
            <Notice tone="ok">{t("{current} MiB. LarpCity pide {wanted} MiB para tu gráfica de {gb} GB: está bien.", { current: s.heap.current_mb ?? 0, wanted: s.heap.recommended_mb, gb: gb(s.heap.vram_mb) })}</Notice>
          ) : (
            <>
              <p className="muted">
                {s.heap.current_mb ? t("Ahora tiene {current} MiB.", { current: s.heap.current_mb }) : t("El driver aún no tiene el ajuste de LarpCity.")}{" "}
                {t("LarpCity pide {wanted} MiB para tu gráfica de {gb} GB: sin eso el juego suele cerrarse al salir de la pantalla de carga (error 0x887A0005).", { wanted: s.heap.recommended_mb, gb: gb(s.heap.vram_mb) })}
              </p>
              <div className="row">
                <Button kind="primary" onClick={() => run("heap", () => api.larpSetupHeap(id, s.heap.recommended_mb))} busy={busy === "heap"} disabled={busy !== null && busy !== "heap"}>
                  {t("ponerla a {wanted} MiB", { wanted: s.heap.recommended_mb })}
                </Button>
              </div>
              <p className="muted">{t("Windows te pedirá permiso de administrador. Solo cambia un ajuste del driver de NVIDIA para larp.exe; no toca nada más.")}</p>
            </>
          )}
        </section>
      ) : null}

      {s.ready && (s.vodka || s.heap.ok) && !changing ? (
        <section className="stack" aria-label={t("Todo listo")}>
          <Notice tone="ok"><strong>{t("Todo listo: no tienes que hacer nada más.")}</strong> {playButton ? t("Ya puedes jugar.") : ""}</Notice>
          {playButton ? <div className="row"><Button kind="primary" onClick={() => { window.location.hash = "jugar"; }}>{t("ir a jugar")}</Button></div> : null}
        </section>
      ) : null}

      {err ? <Notice tone="error">{t(err)}</Notice> : null}
    </div>
  );
}
