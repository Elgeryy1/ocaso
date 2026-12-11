import { ReactNode, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api, Check, errText, Overview } from "../api";
import { Icon } from "../icons";
import { PRESETS } from "../labels";
import { recommend } from "../recommend";
import { Button, Notice, PageHead } from "../ui";

// The problems people actually hit, in their words, each with what is going on and a button that
// fixes it when a button can. Nothing here deletes saves or the shader / pipeline cache.

type Msg = { tone: "ok" | "error" | "info"; text: string } | null;

function Problem({ icon, title, children, open: o }: { icon: string; title: string; children: ReactNode; open?: boolean }) {
  return (
    <details className="problem" open={o}>
      <summary>
        <span className="problem__icon"><Icon name={icon} className="" /></span>
        <span className="problem__title">{title}</span>
        <span className="problem__chev" aria-hidden="true" />
      </summary>
      <div className="problem__body">{children}</div>
    </details>
  );
}

export function Help({ ov, refresh }: { ov: Overview; refresh: () => void }) {
  const running = !!ov.running_pid;
  const [busy, setBusy] = useState<string | null>(null);
  const [msg, setMsg] = useState<Record<string, Msg>>({});
  const [checks, setChecks] = useState<Check[] | null>(null);
  const [games, setGames] = useState<string[] | null>(null);

  const run = async (key: string, f: () => Promise<string | void>) => {
    setBusy(key);
    setMsg((m) => ({ ...m, [key]: null }));
    try {
      const text = await f();
      if (text) setMsg((m) => ({ ...m, [key]: { tone: "ok", text } }));
      refresh();
    } catch (e) {
      setMsg((m) => ({ ...m, [key]: { tone: "error", text: errText(e) } }));
    } finally {
      setBusy(null);
    }
  };
  const say = (key: string) => (msg[key] ? <Notice tone={msg[key]!.tone}>{msg[key]!.text}</Notice> : null);

  const speedUp = () => run("lento", async () => {
    const hw = await api.hardware();
    const rec = recommend(hw);
    const fast = { ...(PRESETS.find((p) => p.id === "rendimiento") ?? PRESETS[0]).values };
    if (!rec.frameGen) fast.frame_generation = "off";
    // Already set this way: say so, so nobody waits for a change that will not come.
    const now = ov.main_settings ? await api.getSettings("main").catch(() => []) : [];
    const same = ov.main_settings && Object.entries(fast).every(([k, v]) => { const o = now.find((x) => x.key === k); return !o || o.value === v; });
    if (ov.config.console === "s" && same) {
      return "Ya lo tenías así: Series S y perfil rendimiento. Si aun así va lento, mira «Va a tirones» y «El juego no arranca o se cierra» aquí debajo, o enchufa el portátil y cierra el navegador mientras juegas.";
    }
    await api.setConfig({ console: "s" });
    if (!ov.main_settings) return "Puesto en Series S. El perfil rendimiento se podrá aplicar cuando el juego haya arrancado una vez.";
    await api.setSettings("main", fast);
    return `Hecho: Series S y perfil rendimiento${rec.frameGen ? " con generación de frames x2" : ""}. ${running ? "Los gráficos cambian al momento; la consola, la próxima vez que abras el juego." : "Se nota la próxima vez que juegues."}`;
  });

  const sharper = (id: string) => run("borroso", async () => {
    if (!ov.main_settings) throw "el juego aún no ha creado sus ajustes: arráncalo una vez y vuelve";
    const hw = await api.hardware();
    const rec = recommend(hw);
    const p = PRESETS.find((x) => x.id === id) ?? PRESETS[1];
    const values = { ...p.values };
    if (!rec.frameGen) values.frame_generation = "off";
    await api.setSettings("main", values);
    return `Perfil ${p.name} puesto. Si ahora va lento, vuelve a «me va lento».`;
  });

  const diagnose = () => run("arranca", async () => {
    const c = await api.diagnose(false);
    setChecks(c.filter((x) => x.status === "fail" || x.status === "warn"));
    return c.some((x) => x.status === "fail") ? undefined : "No he visto nada roto. Si sigue sin arrancar, genera el informe de abajo y pásaselo a quien te ayude.";
  });

  const findGame = () => run("juego", async () => {
    const g = await api.gameFind();
    setGames(g);
    return g.length ? undefined : "No lo he encontrado. Si está en un disco externo, conéctalo y vuelve a buscar.";
  });
  const useGame = (dir: string) => run("juego", async () => `Juego en ${await api.gameSetDir(dir)}.`);
  const pickGame = async () => {
    const dir = await open({ directory: true, title: "Carpeta del juego (la que tiene game_scarlett_master.exe)" });
    if (typeof dir === "string") useGame(dir);
  };

  const setInput = (input: "auto" | "pad" | "mnk") => run("mando", async () => {
    await api.setConfig({ input });
    return input === "pad" ? "Solo mando. Se aplica la próxima vez que abras el juego." : input === "mnk" ? "Solo teclado y ratón." : "Mando y teclado a la vez, como viene.";
  });

  const report = () => run("informe", async () => `Informe guardado en ${await api.zipLogs()}. Pásaselo a quien te ayude: lleva los registros del juego, no tus partidas.`);

  return (
    <div className="page">
      <PageHead title="ayuda" line="Elige lo que te pasa. Te explico por qué y, si se puede arreglar con un botón, aquí está." />
      <div className="problems">
        <Problem icon="lento" title="Me va lento o a pocos fps">
          <p>Casi siempre es la memoria de la gráfica: el modo Series X pide más de lo que cabe en una de 8 GB y el juego se arrastra. Con Series S y el perfil rendimiento va mucho mejor.</p>
          <div className="row"><Button kind="primary" onClick={speedUp} busy={busy === "lento"}>ponerlo en modo rápido</Button></div>
          <p className="muted">Ayuda también: el portátil enchufado y en su modo de más potencia, y cerrar el navegador mientras juegas.</p>
          {say("lento")}
        </Problem>

        <Problem icon="tirones" title="Va a tirones al principio o en zonas nuevas">
          <p>Es normal las primeras veces: el juego prepara los gráficos para tu PC según los va necesitando y los guarda. Cuanto más juegas, menos tirones. No borres la carpeta <code>cache</code> de LarpCity: perderías ese trabajo.</p>
        </Problem>

        <Problem icon="borroso" title="Se ve borroso">
          <p>El perfil rendimiento dibuja a menos resolución para ir más rápido. Si tu PC va sobrado, sube un perfil:</p>
          <div className="row">
            <Button onClick={() => sharper("equilibrado")} busy={busy === "borroso"}>equilibrado</Button>
            <Button onClick={() => sharper("calidad")} busy={busy === "borroso"}>calidad</Button>
          </div>
          {say("borroso")}
        </Problem>

        <Problem icon="roto" title="El juego no arranca o se cierra">
          <p>Reviso LarpCity, el juego, la gráfica y la memoria, y te digo lo que falle.</p>
          <div className="row"><Button kind="primary" onClick={diagnose} busy={busy === "arranca"}>revisar</Button></div>
          {checks && checks.length ? (
            <ul className="checks">
              {checks.map((c) => (
                <li key={c.id} className={`check check--${c.status}`}>
                  <span className="check__status">{c.status === "fail" ? "falla" : "aviso"}</span>
                  <div className="check__body"><h3 className="check__title">{c.title}</h3><p>{c.detail}</p></div>
                  <span />
                </li>
              ))}
            </ul>
          ) : null}
          {say("arranca")}
        </Problem>

        <Problem icon="carpeta" title="Dice que no encuentra el juego">
          <p>LarpCity necesita saber en qué carpeta está el juego. Si lo moviste o está en un disco externo, búscalo otra vez.</p>
          <div className="row">
            <Button kind="primary" onClick={findGame} busy={busy === "juego"}>buscarlo</Button>
            <Button onClick={pickGame} disabled={busy !== null}>elegir la carpeta yo</Button>
          </div>
          {games && games.length ? (
            <ul className="plain">{games.map((g) => <li key={g} className="row"><code>{g}</code><Button kind="quiet" onClick={() => useGame(g)}>usar esta</Button></li>)}</ul>
          ) : null}
          {say("juego")}
        </Problem>

        <Problem icon="red" title="Mi amigo no se puede unir al co-op">
          <ol className="plain">
            <li>Quien monta la partida tiene que estar <strong>ya dentro del juego</strong>, andando por la ciudad, antes de que el otro pulse jugar.</li>
            <li>La primera vez, Windows le pregunta a quien monta la partida si deja pasar la conexión: tiene que decir que sí (red privada).</li>
            <li>Si no estáis en la misma casa, el router de quien monta la partida tiene que dejar pasar el puerto UDP 27960.</li>
            <li>En Co-op, el invitado puede pulsar «probar la conexión» antes de entrar.</li>
          </ol>
          <div className="row"><a className="btn btn--secondary" href="#coop"><span>ir a co-op</span></a></div>
        </Problem>

        <Problem icon="ojo" title="En co-op no veo a mi amigo cuando se baja del coche">
          <p>Pasaba en capítulos donde la historia aparta a uno de los protagonistas: el mod usaba ese mismo personaje y la historia lo escondía. Ocaso ya lo evita. Además:</p>
          <ul className="plain">
            <li>Usad cada uno un personaje distinto (uno Lucía y otro Jason).</li>
            <li>No cambiéis de personaje durante la partida.</li>
            <li>Los dos tenéis que tener la misma versión de Ocaso.</li>
          </ul>
        </Problem>

        <Problem icon="mando" title="El mando no responde (o el teclado sí y no quiero)">
          <div className="row">
            <Button onClick={() => setInput("auto")} busy={busy === "mando"}>mando y teclado</Button>
            <Button onClick={() => setInput("pad")} busy={busy === "mando"}>solo mando</Button>
            <Button onClick={() => setInput("mnk")} busy={busy === "mando"}>solo teclado y ratón</Button>
          </div>
          <p className="muted">Si es un mando de PlayStation, conéctalo antes de abrir el juego.</p>
          {say("mando")}
        </Problem>

        <Problem icon="informe" title="Nada de esto: quiero pedir ayuda">
          <p>Genero un zip con los registros del juego y de Ocaso para que alguien pueda ver qué pasa. No lleva tus partidas.</p>
          <div className="row"><Button onClick={report} busy={busy === "informe"}>generar informe</Button></div>
          {say("informe")}
        </Problem>
      </div>
    </div>
  );
}
