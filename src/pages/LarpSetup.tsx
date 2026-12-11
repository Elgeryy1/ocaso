import { useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";
import { api, errText, GameCheck, LarpSetupState } from "../api";
import { Button, Notice } from "../ui";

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
      setStage(total ? `${what}: ${Math.round((done / total) * 100)} %` : what);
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
    const dir = await open({ directory: true, title: "La carpeta del juego (la que tiene game_scarlett_master.exe)" });
    if (typeof dir === "string") await useDir(dir);
  };

  if (!s) return err ? <Notice tone="error">{err}</Notice> : <p className="muted">Mirando cómo está…</p>;

  const askGame = !s.game?.ok || changing;
  const who = s.vodka ? "VODKA" : "LarpCity";
  const parts = s.parts_missing ?? [];
  const why = (g: GameCheck) => (g.ok ? (g.notes[0] ?? "Completa: tiene el juego, sus archivos .rpf y sus gráficos.") : g.problems.join(". "));

  return (
    <div className="stack">
      <section className="stack" aria-labelledby={`setup-game-${s.id}`}>
        <h3 id={`setup-game-${s.id}`}>1. Dónde está el juego</h3>
        {!askGame && s.game ? (
          <>
            <Notice tone="ok">{who} usa el juego de {s.game.dir}.</Notice>
            {s.game.notes.map((n) => <Notice key={n} tone="warn">{n}</Notice>)}
            <div className="row"><Button kind="quiet" onClick={() => setChanging(true)}>cambiar de carpeta</Button></div>
          </>
        ) : (
          <>
            <p className="muted">La carpeta del juego de Xbox, la que tiene <code>game_scarlett_master.exe</code>. Ocaso no la modifica: solo le dice a {who} dónde está.</p>
            {s.game && !s.game.ok ? <Notice tone="warn">Ahora apunta a {s.game.dir}, que no vale: {s.game.problems.join(". ")}.</Notice> : null}
            {s.candidates.length ? (
              <fieldset className="options" style={{ border: 0, padding: 0, margin: 0 }} disabled={busy !== null}>
                <legend className="visually-hidden">Carpeta del juego</legend>
                {s.candidates.map((g) => (
                  <label key={g.dir} className="option">
                    <input type="radio" name={`game-${s.id}`} checked={choice === g.dir} disabled={!g.ok} onChange={() => setChoice(g.dir)} />
                    <span><span className="option__title">{g.dir}</span><span className="option__line">{why(g)}</span></span>
                  </label>
                ))}
              </fieldset>
            ) : busy === "search" ? null : searched ? (
              <Notice tone="warn">No he encontrado el juego en tus discos. Si está en un disco externo, conéctalo y vuelve a buscar, o elige la carpeta tú.</Notice>
            ) : null}
            {busy === "search" ? <p className="muted" role="status">Buscando el juego en tus discos…</p> : null}
            <div className="row">
              {choice ? <Button kind="primary" onClick={() => useDir(choice)} busy={busy === "game"} disabled={busy !== null && busy !== "game"}>usar esta carpeta</Button> : null}
              <Button onClick={pick} disabled={busy !== null}>elegir la carpeta yo</Button>
              <Button kind="quiet" onClick={search} busy={busy === "search"} disabled={busy !== null && busy !== "search"}>buscar en mi PC</Button>
              {changing ? <Button kind="quiet" onClick={() => setChanging(false)}>dejarla como estaba</Button> : null}
            </div>
          </>
        )}
      </section>

      {s.vodka ? (
        <section className="stack" aria-labelledby={`setup-parts-${s.id}`}>
          <h3 id={`setup-parts-${s.id}`}>2. Lo que VODKA necesita</h3>
          {parts.length === 0 ? (
            <Notice tone="ok">Tiene todo: Direct3D 12, SDL3, DLSS, FSR y Streamline, comprobados uno a uno.</Notice>
          ) : (
            <>
              <p className="muted">Le falta: {parts.join(", ")}. Ocaso lo baja de Microsoft, NVIDIA, AMD y SDL y comprueba cada archivo antes de ponerlo (unos 200 MB).</p>
              <div className="row">
                <Button kind="primary" onClick={() => run("parts", () => api.vodkaParts(s.id))} busy={busy === "parts"} disabled={busy !== null && busy !== "parts"}>bajarlo</Button>
              </div>
              {busy === "parts" ? <p className="muted" role="status">{stage || "Empezando la descarga…"}</p> : null}
            </>
          )}
          {!s.heap.nvidia ? <Notice tone="warn">No veo una gráfica NVIDIA: VODKA está hecho para NVIDIA RTX y puede no arrancar.</Notice> : null}
        </section>
      ) : s.heap.nvidia ? (
        <section className="stack" aria-labelledby={`setup-heap-${s.id}`}>
          <h3 id={`setup-heap-${s.id}`}>2. Memoria de shaders de NVIDIA</h3>
          {s.heap.ok ? (
            <Notice tone="ok">{s.heap.current_mb} MiB. LarpCity pide {s.heap.recommended_mb} MiB para tu gráfica de {gb(s.heap.vram_mb)} GB: está bien.</Notice>
          ) : (
            <>
              <p className="muted">
                {s.heap.current_mb ? `Ahora tiene ${s.heap.current_mb} MiB. ` : "El driver aún no tiene el ajuste de LarpCity. "}
                LarpCity pide {s.heap.recommended_mb} MiB para tu gráfica de {gb(s.heap.vram_mb)} GB: sin eso el juego suele cerrarse al salir de la pantalla de carga (error 0x887A0005).
              </p>
              <div className="row">
                <Button kind="primary" onClick={() => run("heap", () => api.larpSetupHeap(id, s.heap.recommended_mb))} busy={busy === "heap"} disabled={busy !== null && busy !== "heap"}>
                  ponerla a {s.heap.recommended_mb} MiB
                </Button>
              </div>
              <p className="muted">Windows te pedirá permiso de administrador. Solo cambia un ajuste del driver de NVIDIA para larp.exe; no toca nada más.</p>
            </>
          )}
        </section>
      ) : null}

      {s.ready && (s.vodka || s.heap.ok) && !changing ? (
        <section className="stack" aria-label="Todo listo">
          <Notice tone="ok"><strong>Todo listo: no tienes que hacer nada más.</strong> {playButton ? "Ya puedes jugar." : ""}</Notice>
          {playButton ? <div className="row"><Button kind="primary" onClick={() => { window.location.hash = "jugar"; }}>ir a jugar</Button></div> : null}
        </section>
      ) : null}

      {err ? <Notice tone="error">{err}</Notice> : null}
    </div>
  );
}
