import { useEffect, useRef, useState } from "react";
import { ask } from "@tauri-apps/plugin-dialog";
import { api, ConsoleSetupState, errText, GHelperState } from "../api";
import { Button, Field, Notice, Readout, Select } from "../ui";

/** Install, enter and remove Console Mode from the normal Windows account. */
export function ConsoleSetupSection({ running }: { running: boolean }) {
  const [st, setSt] = useState<ConsoleSetupState | null>(null);
  const [gh, setGh] = useState<GHelperState | null>(null);
  const [perf, setPerf] = useState("turbo");
  const [msg, setMsg] = useState<{ tone: "ok" | "error"; text: string } | null>(null);

  const [loadErr, setLoadErr] = useState<string | null>(null);
  const picked = useRef(false);
  const load = () => {
    api.consoleSetupStatus().then((s) => { setSt(s); setLoadErr(null); }).catch((e) => setLoadErr(errText(e)));
    api.ghelperStatus().then((g) => {
      setGh(g);
      // Start from G-Helper's mode once; after that the player's choice stays.
      if (!picked.current && ["turbo", "equilibrado", "silencioso"].includes(g.performance)) { picked.current = true; setPerf(g.performance); }
    }).catch(() => setGh(null));
  };
  useEffect(() => {
    load();
    // The scripts run in their own window: notice when they finish.
    const t = window.setInterval(load, 4000);
    return () => window.clearInterval(t);
  }, []);

  async function run(action: "install" | "reboot" | "remove") {
    setMsg(null);
    if (action === "reboot") {
      const yes = await ask("El PC se reiniciará y entrará directamente en la cuenta Consola con Ocaso a pantalla completa. Guarda lo que tengas abierto. ¿Reiniciar ahora?", { title: "Reiniciar en modo consola", kind: "warning", okLabel: "Reiniciar", cancelLabel: "Cancelar" });
      if (!yes) return;
    }
    try {
      await api.consoleSetup(action, action === "reboot" && gh?.installed ? perf : undefined);
      setMsg({
        tone: "ok",
        text: action === "install"
          ? "Se ha abierto una ventana de PowerShell con permisos de administrador: escribe allí la contraseña para la cuenta Consola."
          : action === "reboot" ? "Acepta los permisos de Windows: el script prepara el inicio automático y reinicia."
          : "Se ha abierto la ventana para quitar el modo consola: confirma allí.",
      });
    } catch (e) { setMsg({ tone: "error", text: errText(e) }); }
  }

  if (!st) return loadErr ? <Notice tone="error">No se pudo leer el estado del modo consola: {loadErr}</Notice> : null;
  return (
    <section className="group" aria-labelledby="ls-console">
      <h2 id="ls-console">modo consola</h2>
      <p className="group__line">
        Una cuenta de Windows aparte, «Consola», que arranca directamente en Ocaso a pantalla completa, sin escritorio ni programas de fondo, y se maneja con el mando.
        Tu cuenta, tus partidas y la caché de shaders de LarpCity no cambian. Se quita entero desde aquí: Windows pide permiso y se borra la cuenta Consola.
        La primera partida en Consola puede dar algún tirón mientras el driver de NVIDIA prepara su propia caché para esa cuenta.
      </p>
      {!st.available ? <Notice tone="error">Faltan los scripts del modo consola en esta instalación de Ocaso.</Notice> : null}
      <dl className="readouts">
        <Readout label="estado" value={st.installed ? `instalado, cuenta ${st.user}` : "sin instalar"} />
        {st.installed ? <Readout label="desde" value={st.installed_at} /> : null}
        {gh?.installed ? <Readout label="G-Helper" value={`${gh.performance}, gráfica ${gh.gpu}${gh.running ? "" : " (cerrado)"}`} /> : null}
      </dl>
      {st.autologon_pending ? <Notice tone="ok">El próximo arranque entra en modo consola.</Notice> : null}
      {gh?.installed && gh.gpu === "eco" ? (
        <Notice tone="warn">G-Helper tiene la gráfica en modo Eco: la RTX está apagada. Ponla en Estándar u Ultimate en G-Helper antes de reiniciar.</Notice>
      ) : null}
      {st.installed && gh?.installed ? (
        <Field label="Modo de rendimiento en consola" htmlFor="ls-perf"
          hint={gh.gpu === "ultimate" ? "La gráfica ya está en Ultimate: la RTX dibuja la pantalla directamente." : "Para algo más de rendimiento, pon la gráfica en Ultimate en G-Helper: pide reiniciar, y este reinicio ya vale."}>
          <Select id="ls-perf" value={perf} options={["turbo", "equilibrado", "silencioso"]} onChange={(v) => { picked.current = true; setPerf(v); }} />
        </Field>
      ) : null}
      <div className="row">
        {st.installed ? (
          <>
            <Button kind="primary" onClick={() => run("reboot")} disabled={running || !st.available}>reiniciar en modo consola</Button>
            <Button onClick={() => run("install")} disabled={!st.available}>reparar o cambiar contraseña</Button>
            <Button kind="quiet" onClick={() => run("remove")} disabled={!st.available}>quitar modo consola</Button>
          </>
        ) : (
          <Button kind="primary" onClick={() => run("install")} disabled={!st.available}>instalar modo consola</Button>
        )}
      </div>
      {running ? <p className="field__hint">Cierra el juego antes de reiniciar.</p> : null}
      {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}
      <p className="field__hint">
        Para salir del modo consola: botón Start del mando, «volver a Windows». También se entra eligiendo la cuenta Consola en la pantalla de inicio. Ctrl+Alt+Supr funciona siempre.
      </p>
    </section>
  );
}
