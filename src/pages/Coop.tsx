import { useEffect, useState } from "react";
import { api, CoopConfig, CoopStatus, errText, fmt1, fmtInt, Overview, PingResult } from "../api";
import { t } from "../i18n";
import { Button, Field, Notice, PageHead, Readout, Segmented, Toggle } from "../ui";

const KEYS: [string, string][] = [
  ["Insert", t("abre y cierra el menú co-op (conectar, personaje, ropa, coches, dinero)")],
  [t("RePág"), t("envía 1.000 $ al otro jugador")],
  [t("AvPág"), t("guarda el coche en el que vas o pide tu coche")],
  [t("Inicio"), t("panel de red: ping, retardo y distancia al otro jugador")],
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
    const timer = window.setInterval(poll, 2000);
    return () => window.clearInterval(timer);
  }, [inCoop]);

  const fresh = status && status.running && Date.now() - status.updated_ms < 10000 ? status : null;
  const localInvite = `${ov.lan_ip || t("tu-ip")}:${draft.port} | ${draft.token}`;
  const shownInvite = fresh?.invite || localInvite;

  async function save(next: CoopConfig) {
    setDraft(next);
    try { await api.setCoop(next); refresh(); } catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); }
  }

  async function run(key: string, f: () => Promise<unknown>, ok?: string) {
    setBusy(key);
    setMsg(null);
    try { await f(); if (ok) setMsg({ tone: "ok", text: ok }); refresh(); } catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); } finally { setBusy(null); }
  }

  async function play() {
    setBusy("play");
    setMsg(null);
    try {
      await api.setCoop(draft);
      const r = await api.play("coop");
      const parts = [t("LarpCity arrancado en co-op (proceso {pid}).", { pid: r.pid })];
      if (r.backup) parts.push(`${t(r.backup)}.`);
      parts.push(draft.role === "host" ? t("Cuando estés dentro del juego, pasa la invitación a tu amigo.") : t("Te conectas solo al entrar al juego."));
      setMsg({ tone: "ok", text: parts.join(" ") });
      refresh();
    } catch (e) {
      setMsg({ tone: "error", text: t(errText(e)) });
    } finally {
      setBusy(null);
    }
  }

  async function copyInvite() {
    try { await navigator.clipboard.writeText(shownInvite); setMsg({ tone: "ok", text: t("Invitación copiada. Pásala por un chat privado: con ella se entra a tu partida.") }); }
    catch { setMsg({ tone: "error", text: t("No se pudo copiar: selecciónala y cópiala a mano.") }); }
  }

  return (
    <div className="page">
      <PageHead
        title="co-op"
        line={t("Dos jugadores por internet, cada uno en su PC con su propio juego y LarpCity. Usa larp-gta6-coop 4.2, un mod experimental de la comunidad compilado aquí desde su código.")}
      />

      {!ov.coop_ready ? (
        <section className="sandbox-setup" aria-labelledby="coop-setup">
          <h2 id="coop-setup">{t("preparar el perfil co-op")}</h2>
          <p>{t("Es un perfil aparte, como el sandbox: sus propias partidas y mods, la misma caché de shaders. Historia no carga nunca el mod co-op.")}</p>
          <div className="row">
            <Button onClick={() => run("init", () => api.initCoop(true), t("Perfil co-op listo con una copia de tus partidas."))} busy={busy === "init"} disabled={running}>
              {t("crear con copia de mis partidas")}
            </Button>
            <Button kind="quiet" onClick={() => run("init", () => api.initCoop(false), t("Perfil co-op listo."))} disabled={running || busy !== null}>
              {t("crear vacío, para unirme a otro")}
            </Button>
          </div>
        </section>
      ) : (
        <>
          <section className="ticket blueprint" aria-label={t("Sesión co-op")}>
            <div className="ticket__row">
              <div className="ticket__console">
                <span className="field__label" id="coop-role">{t("tu papel")}</span>
                <Segmented
                  name="papel"
                  labelledBy="coop-role"
                  value={draft.role}
                  disabled={running}
                  onChange={(v) => save({ ...draft, role: v as "host" | "join" })}
                  options={[{ value: "host", label: t("anfitrión") }, { value: "join", label: t("unirme a un amigo") }]}
                />
                <p className="field__hint">
                  {draft.role === "host"
                    ? t("Tu mundo y tu partida son los de la sesión: tu amigo recibe una copia de tu partida al entrar.")
                    : t("Entras en el mundo del anfitrión. Antes de arrancar, Ocaso pide su partida y guarda la tuya en una copia.")}
                </p>
                <Field label={t("Tu nombre en la partida")} htmlFor="coop-name">
                  <input id="coop-name" className="input" value={draft.name} maxLength={24} disabled={running}
                    onChange={(e) => setDraft({ ...draft, name: e.target.value })} onBlur={() => save(draft)} />
                </Field>
              </div>
              <div className="ticket__toggles">
                {draft.role === "host" ? (
                  <>
                    <Field label={t("Puerto UDP")} htmlFor="coop-port" hint={t("27960 si no tienes otro motivo.")}>
                      <input id="coop-port" className="input" inputMode="numeric" value={draft.port} disabled={running}
                        onChange={(e) => setDraft({ ...draft, port: Math.max(1, Math.min(65535, Number(e.target.value.replace(/\D/g, "")) || 0)) })}
                        onBlur={() => save(draft)} />
                    </Field>
                    <Toggle id="coop-upnp" label={t("abrir el puerto en el router (UPnP)")} checked={draft.upnp} disabled={running} onChange={(v) => save({ ...draft, upnp: v })} />
                  </>
                ) : (
                  <Field label={t("Invitación del anfitrión")} htmlFor="coop-invite" hint={draft.host ? t("Ahora: {host}", { host: draft.host }) : t("Tiene la forma ip:puerto | código.")}>
                    <div className="row">
                      <input id="coop-invite" className="input" value={invite} placeholder="88.12.3.4:27960 | 3f9a1c07b2e4d865" disabled={running}
                        onChange={(e) => setInvite(e.target.value)} />
                      <Button onClick={() => run("invite", () => api.coopJoinInvite(invite), t("Invitación guardada.")).then(() => setInvite(""))} busy={busy === "invite"} disabled={running || !invite.trim()}>
                        {t("usar")}
                      </Button>
                    </div>
                  </Field>
                )}
              </div>
            </div>

            {draft.role === "host" ? (
              <p className="invite">
                <span className="field__label">{fresh?.invite ? t("invitación, con la IP pública del router") : t("invitación, con la IP de tu red local hasta que entres al juego")}</span>
                <code>{shownInvite}</code>
              </p>
            ) : null}
            {inCoop ? (
              <dl className="readouts">
                <Readout label={t("otro jugador")} value={fresh ? (fresh.peer_connected ? fresh.peer_name || t("conectado") : t("esperando conexión")) : t("arrancando el mod")} live />
                <Readout label="ping" value={fresh?.rtt_ms != null ? `${fmtInt(fresh.rtt_ms)} ms` : t("sin dato")} />
                <Readout label={t("mod enganchado al juego")} value={fresh ? (fresh.natives_bound ? t("sí") : t("todavía no")) : "…"} />
                {fresh?.toast ? <Readout label={t("último aviso del mod")} value={t(fresh.toast)} /> : null}
              </dl>
            ) : null}

            <div className="row">
              <Button kind="primary" onClick={play} busy={busy === "play"} disabled={running || busy !== null}>
                {draft.role === "host" ? t("jugar co-op como anfitrión") : t("unirme y jugar")}
              </Button>
              {draft.role === "host" ? (
                <>
                  <Button onClick={copyInvite}>{t("copiar invitación")}</Button>
                  <Button kind="quiet" onClick={() => run("code", api.coopNewCode, t("Código nuevo: la invitación anterior ya no sirve."))} disabled={running}>
                    {t("código nuevo")}
                  </Button>
                </>
              ) : null}
            </div>
            {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}
          </section>

          <section className="group" aria-labelledby="coop-test">
            <h2 id="coop-test">{t("probar la conexión")}</h2>
            <p className="group__line">
              {t("Sin abrir el juego: comprueba si los dos portátiles se ven en esta red, con el mismo puerto y código que usará el co-op.")}
              {draft.role === "host"
                ? " " + t("Pon la prueba en marcha aquí y pide a tu amigo que pulse «probar» en su Ocaso, en «unirme a un amigo», con tu invitación.")
                : " " + t("El anfitrión pone su prueba en marcha (o ya está en el juego en co-op) y tú pruebas con su invitación.")}
            </p>
            {draft.role === "host" ? (
              <div className="row">
                <Button onClick={() => run("echo", () => api.coopEcho(!echo).then(setEcho))} busy={busy === "echo"} disabled={running}>
                  {echo ? t("parar la prueba") : t("esperar la prueba de mi amigo")}
                </Button>
                {echo ? <span className="state state--live" role="status">{t("esperando en el puerto UDP {port}", { port: draft.port })}</span> : null}
              </div>
            ) : (
              <div className="row">
                <Button onClick={() => run("ping", () => api.coopPing().then(setPing))} busy={busy === "ping"} disabled={!draft.host}>{t("probar")}</Button>
              </div>
            )}
            {draft.role === "host" && echo ? (
              <p className="field__hint">{t("Si Windows pregunta por coop-bot.exe, acepta. Si tu portátil no deja aceptarlo, que haga de anfitrión tu amigo.")}</p>
            ) : null}
            {ping && draft.role === "join" ? (
              <>
                <Notice tone={ping.ok ? (ping.received < ping.sent ? "warn" : "ok") : "error"}>{t(ping.detail)}</Notice>
                {ping.received > 0 ? (
                  <dl className="readouts">
                    <Readout label={t("respuestas")} value={t("{got} de {sent}", { got: ping.received, sent: ping.sent })} />
                    <Readout label={t("ping medio")} value={ping.avg_ms != null ? `${fmt1(ping.avg_ms)} ms` : t("sin dato")} />
                    <Readout label={t("ping máximo")} value={ping.max_ms != null ? `${fmt1(ping.max_ms)} ms` : t("sin dato")} />
                    <Readout label={t("contesta")} value={ping.host_name === "EchoHost" ? t("la prueba del anfitrión") : ping.host_name || t("el anfitrión")} />
                  </dl>
                ) : null}
              </>
            ) : null}
          </section>

          <section className="group" aria-labelledby="coop-keys">
            <h2 id="coop-keys">{t("teclas dentro del juego")}</h2>
            <table className="table">
              <thead><tr><th scope="col">{t("Tecla")}</th><th scope="col">{t("Qué hace")}</th></tr></thead>
              <tbody>{KEYS.map(([k, d]) => <tr key={k}><td><kbd>{k}</kbd></td><td>{d}</td></tr>)}</tbody>
            </table>
            <p className="group__line">{t("Las F5 a F10 siguen siendo de LarpCity; el mod original las usaba y aquí se han movido para que no choquen.")}</p>
          </section>

          <section className="group" aria-labelledby="coop-limits">
            <h2 id="coop-limits">{t("antes de jugar")}</h2>
            <ul className="plain">
              <li>{t("Tu amigo necesita su propio juego, LarpCity 1.3 y Ocaso, la misma versión que tú.")}</li>
              <li>{t("La primera vez que seas anfitrión, Windows pregunta si larp.exe puede recibir conexiones: acepta para tu red.")}</li>
              <li>{t("Si tu router no acepta UPnP, la invitación sale con tu IP local y solo sirve en tu casa: abre a mano el puerto UDP {port} hacia este PC y pásale tu IP pública.", { port: draft.port })}</li>
              <li>{t("Es un mod en pruebas. Se ven los dos jugadores y los coches; tráfico, policía, disparos y misiones no van sincronizados del todo. Habrá tirones y algún cierre.")}</li>
            </ul>
          </section>
        </>
      )}
    </div>
  );
}
