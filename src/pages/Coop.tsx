import { useEffect, useState } from "react";
import { api, CoopConfig, CoopStatus, errText, fmt1, fmtInt, Overview, PingResult } from "../api";
import { Button, Field, Notice, PageHead, Readout, Segmented, Toggle } from "../ui";

const KEYS: [string, string][] = [
  ["Insert", "abre y cierra el menú co-op (conectar, personaje, ropa, coches, dinero)"],
  ["RePág", "envía 1.000 $ al otro jugador"],
  ["AvPág", "guarda el coche en el que vas o pide tu coche"],
  ["Inicio", "panel de red: ping, retardo y distancia al otro jugador"],
];

export function Coop({ ov, refresh }: { ov: Overview; refresh: () => void }) {
  const running = !!ov.running_pid;
  const inCoop = running && ov.session?.profile === "coop";
  const [draft, setDraft] = useState<CoopConfig>(ov.config.coop);
  const [invite, setInvite] = useState("");
  const [status, setStatus] = useState<CoopStatus | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [msg, setMsg] = useState<{ tone: "ok" | "error" | "info"; text: string } | null>(null);
  const [echo, setEcho] = useState(false);
  const [ping, setPing] = useState<PingResult | null>(null);

  useEffect(() => { api.coopEchoRunning().then(setEcho).catch(() => setEcho(false)); }, [running]);

  useEffect(() => setDraft(ov.config.coop), [ov.config.coop]);

  useEffect(() => {
    if (!inCoop) { setStatus(null); return; }
    const poll = () => api.coopStatus().then(setStatus).catch(() => undefined);
    poll();
    const t = window.setInterval(poll, 2000);
    return () => window.clearInterval(t);
  }, [inCoop]);

  const fresh = status && status.running && Date.now() - status.updated_ms < 10000 ? status : null;
  const localInvite = `${ov.lan_ip || "tu-ip"}:${draft.port} | ${draft.token}`;
  const shownInvite = fresh?.invite || localInvite;

  async function save(next: CoopConfig) {
    setDraft(next);
    try { await api.setCoop(next); refresh(); } catch (e) { setMsg({ tone: "error", text: errText(e) }); }
  }

  async function run(key: string, f: () => Promise<unknown>, ok?: string) {
    setBusy(key);
    setMsg(null);
    try { await f(); if (ok) setMsg({ tone: "ok", text: ok }); refresh(); } catch (e) { setMsg({ tone: "error", text: errText(e) }); } finally { setBusy(null); }
  }

  async function play() {
    setBusy("play");
    setMsg(null);
    try {
      await api.setCoop(draft);
      const r = await api.play("coop");
      const parts = [`LarpCity arrancado en co-op (proceso ${r.pid}).`];
      if (r.backup) parts.push(`${r.backup}.`);
      parts.push(draft.role === "host" ? "Cuando estés dentro del juego, pasa la invitación a tu amigo." : "Te conectas solo al entrar al juego.");
      setMsg({ tone: "ok", text: parts.join(" ") });
      refresh();
    } catch (e) {
      setMsg({ tone: "error", text: errText(e) });
    } finally {
      setBusy(null);
    }
  }

  async function copyInvite() {
    try { await navigator.clipboard.writeText(shownInvite); setMsg({ tone: "ok", text: "Invitación copiada. Pásala por un chat privado: con ella se entra a tu partida." }); }
    catch { setMsg({ tone: "error", text: "No se pudo copiar: selecciónala y cópiala a mano." }); }
  }

  return (
    <div className="page">
      <PageHead
        title="co-op"
        line="Dos jugadores por internet, cada uno en su PC con su propio juego y LarpCity. Usa larp-gta6-coop 4.2, un mod experimental de la comunidad compilado aquí desde su código."
      />

      {!ov.coop_ready ? (
        <section className="sandbox-setup" aria-labelledby="coop-setup">
          <h2 id="coop-setup">preparar el perfil co-op</h2>
          <p>Es un perfil aparte, como el sandbox: sus propias partidas y mods, la misma caché de shaders. Historia no carga nunca el mod co-op.</p>
          <div className="row">
            <Button onClick={() => run("init", () => api.initCoop(true), "Perfil co-op listo con una copia de tus partidas.")} busy={busy === "init"} disabled={running}>
              crear con copia de mis partidas
            </Button>
            <Button kind="quiet" onClick={() => run("init", () => api.initCoop(false), "Perfil co-op listo.")} disabled={running || busy !== null}>
              crear vacío, para unirme a otro
            </Button>
          </div>
        </section>
      ) : (
        <>
          <section className="ticket blueprint" aria-label="Sesión co-op">
            <div className="ticket__row">
              <div className="ticket__console">
                <span className="field__label" id="coop-role">tu papel</span>
                <Segmented
                  name="papel"
                  labelledBy="coop-role"
                  value={draft.role}
                  disabled={running}
                  onChange={(v) => save({ ...draft, role: v as "host" | "join" })}
                  options={[{ value: "host", label: "anfitrión" }, { value: "join", label: "unirme a un amigo" }]}
                />
                <p className="field__hint">
                  {draft.role === "host"
                    ? "Tu mundo y tu partida son los de la sesión: tu amigo recibe una copia de tu partida al entrar."
                    : "Entras en el mundo del anfitrión. Antes de arrancar, Ocaso pide su partida y guarda la tuya en una copia."}
                </p>
                <Field label="Tu nombre en la partida" htmlFor="coop-name">
                  <input id="coop-name" className="input" value={draft.name} maxLength={24} disabled={running}
                    onChange={(e) => setDraft({ ...draft, name: e.target.value })} onBlur={() => save(draft)} />
                </Field>
              </div>
              <div className="ticket__toggles">
                {draft.role === "host" ? (
                  <>
                    <Field label="Puerto UDP" htmlFor="coop-port" hint="27960 si no tienes otro motivo.">
                      <input id="coop-port" className="input" inputMode="numeric" value={draft.port} disabled={running}
                        onChange={(e) => setDraft({ ...draft, port: Math.max(1, Math.min(65535, Number(e.target.value.replace(/\D/g, "")) || 0)) })}
                        onBlur={() => save(draft)} />
                    </Field>
                    <Toggle id="coop-upnp" label="abrir el puerto en el router (UPnP)" checked={draft.upnp} disabled={running} onChange={(v) => save({ ...draft, upnp: v })} />
                  </>
                ) : (
                  <Field label="Invitación del anfitrión" htmlFor="coop-invite" hint={draft.host ? `Ahora: ${draft.host}` : "Tiene la forma ip:puerto | código."}>
                    <div className="row">
                      <input id="coop-invite" className="input" value={invite} placeholder="88.12.3.4:27960 | 3f9a1c07b2e4d865" disabled={running}
                        onChange={(e) => setInvite(e.target.value)} />
                      <Button onClick={() => run("invite", () => api.coopJoinInvite(invite), "Invitación guardada.").then(() => setInvite(""))} busy={busy === "invite"} disabled={running || !invite.trim()}>
                        usar
                      </Button>
                    </div>
                  </Field>
                )}
              </div>
            </div>

            {draft.role === "host" ? (
              <p className="invite">
                <span className="field__label">{fresh?.invite ? "invitación, con la IP pública del router" : "invitación, con la IP de tu red local hasta que entres al juego"}</span>
                <code>{shownInvite}</code>
              </p>
            ) : null}
            {inCoop ? (
              <dl className="readouts">
                <Readout label="otro jugador" value={fresh ? (fresh.peer_connected ? fresh.peer_name || "conectado" : "esperando conexión") : "arrancando el mod"} live />
                <Readout label="ping" value={fresh?.rtt_ms != null ? `${fmtInt(fresh.rtt_ms)} ms` : "sin dato"} />
                <Readout label="mod enganchado al juego" value={fresh ? (fresh.natives_bound ? "sí" : "todavía no") : "…"} />
                {fresh?.toast ? <Readout label="último aviso del mod" value={fresh.toast} /> : null}
              </dl>
            ) : null}

            <div className="row">
              <Button kind="primary" onClick={play} busy={busy === "play"} disabled={running || busy !== null}>
                {draft.role === "host" ? "jugar co-op como anfitrión" : "unirme y jugar"}
              </Button>
              {draft.role === "host" ? (
                <>
                  <Button onClick={copyInvite}>copiar invitación</Button>
                  <Button kind="quiet" onClick={() => run("code", api.coopNewCode, "Código nuevo: la invitación anterior ya no sirve.")} disabled={running}>
                    código nuevo
                  </Button>
                </>
              ) : null}
            </div>
            {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}
          </section>

          <section className="group" aria-labelledby="coop-test">
            <h2 id="coop-test">probar la conexión</h2>
            <p className="group__line">
              Sin abrir el juego: comprueba si los dos portátiles se ven en esta red, con el mismo puerto y código que usará el co-op.
              {draft.role === "host"
                ? " Pon la prueba en marcha aquí y pide a tu amigo que pulse «probar» en su Ocaso, en «unirme a un amigo», con tu invitación."
                : " El anfitrión pone su prueba en marcha (o ya está en el juego en co-op) y tú pruebas con su invitación."}
            </p>
            {draft.role === "host" ? (
              <div className="row">
                <Button onClick={() => run("echo", () => api.coopEcho(!echo).then(setEcho))} busy={busy === "echo"} disabled={running}>
                  {echo ? "parar la prueba" : "esperar la prueba de mi amigo"}
                </Button>
                {echo ? <span className="state state--live" role="status">esperando en el puerto UDP {draft.port}</span> : null}
              </div>
            ) : (
              <div className="row">
                <Button onClick={() => run("ping", () => api.coopPing().then(setPing))} busy={busy === "ping"} disabled={!draft.host}>probar</Button>
              </div>
            )}
            {draft.role === "host" && echo ? (
              <p className="field__hint">Si Windows pregunta por coop-bot.exe, acepta. Si tu portátil no deja aceptarlo, que haga de anfitrión tu amigo.</p>
            ) : null}
            {ping && draft.role === "join" ? (
              <>
                <Notice tone={ping.ok ? (ping.received < ping.sent ? "warn" : "ok") : "error"}>{ping.detail}</Notice>
                {ping.received > 0 ? (
                  <dl className="readouts">
                    <Readout label="respuestas" value={`${ping.received} de ${ping.sent}`} />
                    <Readout label="ping medio" value={ping.avg_ms != null ? `${fmt1(ping.avg_ms)} ms` : "sin dato"} />
                    <Readout label="ping máximo" value={ping.max_ms != null ? `${fmt1(ping.max_ms)} ms` : "sin dato"} />
                    <Readout label="contesta" value={ping.host_name === "EchoHost" ? "la prueba del anfitrión" : ping.host_name || "el anfitrión"} />
                  </dl>
                ) : null}
              </>
            ) : null}
          </section>

          <section className="group" aria-labelledby="coop-keys">
            <h2 id="coop-keys">teclas dentro del juego</h2>
            <table className="table">
              <thead><tr><th scope="col">Tecla</th><th scope="col">Qué hace</th></tr></thead>
              <tbody>{KEYS.map(([k, d]) => <tr key={k}><td><kbd>{k}</kbd></td><td>{d}</td></tr>)}</tbody>
            </table>
            <p className="group__line">Las F5 a F10 siguen siendo de LarpCity; el mod original las usaba y aquí se han movido para que no choquen.</p>
          </section>

          <section className="group" aria-labelledby="coop-limits">
            <h2 id="coop-limits">antes de jugar</h2>
            <ul className="plain">
              <li>Tu amigo necesita su propio juego, LarpCity 1.3 y Ocaso, la misma versión que tú.</li>
              <li>La primera vez que seas anfitrión, Windows pregunta si larp.exe puede recibir conexiones: acepta para tu red.</li>
              <li>Si tu router no acepta UPnP, la invitación sale con tu IP local y solo sirve en tu casa: abre a mano el puerto UDP {draft.port} hacia este PC y pásale tu IP pública.</li>
              <li>Es un mod en pruebas. Se ven los dos jugadores y los coches; tráfico, policía, disparos y misiones no van sincronizados del todo. Habrá tirones y algún cierre.</li>
            </ul>
          </section>
        </>
      )}
    </div>
  );
}
