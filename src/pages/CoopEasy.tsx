import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api, CoopModState, CoopStatus, errText, fmtInt, Overview, PingResult } from "../api";
import { t } from "../i18n";
import { Button, Notice, PageHead, Readout } from "../ui";

// Co-op as two paths: "monto la partida" and "me uno". Each is a short list of numbered steps
// that tick themselves off as they happen, so nobody has to know what a port or an IP is.

type Msg = { tone: "ok" | "error" | "info"; text: string } | null;

export function CoopEasy({ ov, refresh }: { ov: Overview; refresh: () => void }) {
  const running = !!ov.running_pid;
  const inCoop = running && ov.session?.profile === "coop";
  const cfg = ov.config.coop;
  const [mod, setMod] = useState<CoopModState | null>(null);
  const [role, setRole] = useState<"host" | "join">(cfg.role);
  const [name, setName] = useState(cfg.name);
  const [invite, setInvite] = useState("");
  const [status, setStatus] = useState<CoopStatus | null>(null);
  const [ping, setPing] = useState<PingResult | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [msg, setMsg] = useState<Msg>(null);

  useEffect(() => { api.coopModState().then(setMod).catch(() => setMod(null)); }, []);
  useEffect(() => { setRole(cfg.role); setName(cfg.name); }, [cfg.role, cfg.name]);
  useEffect(() => {
    if (!inCoop) { setStatus(null); return; }
    const poll = () => api.coopStatus().then(setStatus).catch(() => undefined);
    poll();
    const timer = window.setInterval(poll, 2000);
    return () => window.clearInterval(timer);
  }, [inCoop]);

  const run = async (key: string, f: () => Promise<string | void>) => {
    setBusy(key);
    setMsg(null);
    try {
      const done = await f();
      if (done) setMsg({ tone: "ok", text: done });
      refresh();
    } catch (e) {
      setMsg({ tone: "error", text: t(errText(e)) });
    } finally {
      setBusy(null);
    }
  };

  const fresh = status && status.running && Date.now() - status.updated_ms < 10000 ? status : null;
  const myInvite = fresh?.invite || `${ov.lan_ip || t("tu-ip")}:${cfg.port} | ${cfg.token}`;
  const saveRole = (r: "host" | "join") => { setRole(r); run("role", async () => { await api.setCoop({ ...cfg, role: r, name: name.trim() || "Jugador" }); }); };
  const saveName = () => run("name", async () => { await api.setCoop({ ...cfg, role, name: name.trim() || "Jugador" }); });

  const addMod = async () => {
    const files = await open({ multiple: true, title: t("Elige coop_mod.dll y coop-bot.exe"), filters: [{ name: t("Mod co-op"), extensions: ["dll", "exe"] }] });
    if (!files) return;
    const list = Array.isArray(files) ? files : [files];
    run("mod", async () => { const m = await api.coopModImport(list.map(String)); setMod(m); return m.installed && m.bot ? t("Mod co-op añadido.") : t("Falta uno de los dos archivos: elige coop_mod.dll y coop-bot.exe."); });
  };

  const prepare = (from: "main" | "sandbox" | "none") => run("prep", async () => {
    const r = await api.initCoopFrom(from);
    const base = r ? t("Co-op preparado: {r}.", { r: t(r) }) : t("Co-op preparado.");
    return `${base} ${from === "sandbox" ? t("Tus partidas de sandbox no se tocan.") : t("Tus partidas de historia no se tocan.")}`;
  });

  const play = () => run("play", async () => {
    await api.setCoop({ ...cfg, role, name: name.trim() || "Jugador" });
    await api.play("coop");
    return role === "host" ? t("Abriendo el juego. Si Windows pregunta por el firewall, di que sí.") : t("Abriendo el juego: entrarás en la partida de tu amigo.");
  });

  const join = () => run("invite", async () => { await api.coopJoinInvite(invite); setInvite(""); return t("Invitación guardada."); });
  const test = () => run("ping", async () => { const p = await api.coopPing(); setPing(p); return undefined; });
  const copy = async () => {
    try { await navigator.clipboard.writeText(myInvite); setMsg({ tone: "ok", text: t("Invitación copiada. Pásasela a tu amigo por un chat privado.") }); }
    catch { setMsg({ tone: "error", text: t("No se pudo copiar: selecciónala y cópiala a mano.") }); }
  };

  const connected = !!fresh?.peer_connected;

  return (
    <div className="page">
      <PageHead title="co-op" line={t("Jugad dos, cada uno en su PC. Uno monta la partida y el otro se une a ella.")} />
      {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}

      {mod && !(mod.installed && mod.bot) ? (
        <section className="group" aria-labelledby="mod-h">
          <h2 id="mod-h">{t("falta el mod co-op")}</h2>
          <p className="group__line">{t("El co-op funciona con larp-gta6-coop, un mod de la comunidad. Ocaso no lo trae dentro porque su autor no ha publicado una licencia que permita repartirlo. Pídele los dos archivos (coop_mod.dll y coop-bot.exe) a quien te pasó Ocaso, o compílalo con las instrucciones de la página de Ocaso en GitHub.")}</p>
          <div className="row"><Button kind="primary" onClick={addMod} busy={busy === "mod"}>{t("añadir el mod co-op")}</Button></div>
        </section>
      ) : null}

      {!ov.coop_ready ? (
        <section className="group" aria-labelledby="prep-h">
          <h2 id="prep-h">{t("primero, ¿con qué partida jugáis?")}</h2>
          <p className="group__line">{t("El co-op tiene sus propias partidas. Elige de dónde copiarlas: las originales no se tocan. Solo importa la de quien monta la partida; el que se une recibe esa.")}</p>
          <div className="row">
            <Button kind="primary" onClick={() => prepare("main")} busy={busy === "prep"} disabled={running}>{t("copiar mi historia")}</Button>
            {ov.sandbox_ready ? <Button onClick={() => prepare("sandbox")} disabled={running || busy !== null}>{t("copiar mi sandbox")}</Button> : null}
            <Button kind="quiet" onClick={() => prepare("none")} disabled={running || busy !== null}>{t("empezar de cero")}</Button>
          </div>
        </section>
      ) : (
        <>
          <div className="choice" role="radiogroup" aria-label={t("Qué vas a hacer")}>
            <button type="button" role="radio" aria-checked={role === "host"} className={"card" + (role === "host" ? " card--active card--sun" : "")} onClick={() => saveRole("host")} disabled={running}>
              <span className="card__title">{t("Monto la partida")}</span>
              <span className="card__line">{t("Juegas en tu mundo y tu amigo entra en él.")}</span>
            </button>
            <button type="button" role="radio" aria-checked={role === "join"} className={"card" + (role === "join" ? " card--active card--sun" : "")} onClick={() => saveRole("join")} disabled={running}>
              <span className="card__title">{t("Me uno a un amigo")}</span>
              <span className="card__line">{t("Entras en la partida que ha montado él.")}</span>
            </button>
          </div>

          <section className="group" aria-labelledby="steps-h">
            <h2 id="steps-h">{role === "host" ? t("montar la partida") : t("unirte")}</h2>
            <div className="row">
              <label className="field__label" htmlFor="coop-name">{t("Tu nombre en la partida")}</label>
              <input id="coop-name" className="input" style={{ maxWidth: "18rem" }} value={name} maxLength={24} onChange={(e) => setName(e.target.value)} onBlur={saveName} disabled={running} />
            </div>
            {role === "host" ? (
              <ol className="steps">
                <li className={inCoop ? "is-done" : ""}><span><strong>{t("Abre el juego en co-op")}</strong> {t("con el botón de abajo. La primera vez Windows te preguntará si deja pasar la conexión: pulsa")} <strong>{t("Permitir")}</strong>.</span></li>
                <li className={fresh ? "is-done" : ""}><span><strong>{t("Carga tu partida")}</strong> {t("y espera a estar andando por la ciudad. Tu amigo no debe entrar antes.")}</span></li>
                <li className={connected ? "is-done" : ""}>
                  <span>
                    <strong>{t("Pásale la invitación")}</strong> {t("a tu amigo:")}
                    <span className="invite" style={{ marginTop: 8 }}><code>{myInvite}</code></span>
                    <span className="row" style={{ marginTop: 8 }}><Button onClick={copy}>{t("copiar invitación")}</Button></span>
                    {fresh?.invite ? null : (
                      <span className="muted" style={{ display: "block", marginTop: 6 }}>
                        {t("Ahora lleva la dirección de tu casa: solo sirve si tu amigo está en tu mismo wifi. Si juega desde su casa, copia la invitación cuando ya estés dentro del juego: entonces sale la de internet.")}
                      </span>
                    )}
                  </span>
                </li>
                <li className={connected ? "is-done" : ""}><span><strong>{t("Elegid personajes distintos")}</strong> {t("(uno Lucía, otro Jason) y no los cambiéis durante la partida.")}</span></li>
              </ol>
            ) : (
              <ol className="steps">
                <li className={cfg.host ? "is-done" : ""}>
                  <span>
                    <strong>{t("Pega la invitación")}</strong> {t("que te ha mandado tu amigo")}{cfg.host ? ` ${t("(ahora: {host})", { host: cfg.host })}` : ""}.
                    <span className="row" style={{ marginTop: 8 }}>
                      <label className="visually-hidden" htmlFor="coop-invite">{t("Invitación")}</label>
                      <input id="coop-invite" className="input" style={{ maxWidth: "26rem" }} placeholder="192.168.1.20:27960 | código" value={invite} onChange={(e) => setInvite(e.target.value)} disabled={running} />
                      <Button onClick={join} busy={busy === "invite"} disabled={running || !invite.trim()}>{t("guardar")}</Button>
                    </span>
                  </span>
                </li>
                <li className={ping?.ok ? "is-done" : ""}>
                  <span>
                    <strong>{t("Espera a que tu amigo esté dentro del juego")}</strong> {t("y prueba la conexión.")}
                    <span className="row" style={{ marginTop: 8 }}><Button onClick={test} busy={busy === "ping"} disabled={!cfg.host}>{t("probar la conexión")}</Button></span>
                    {ping ? <Notice tone={ping.ok ? "ok" : "warn"}>{t(ping.detail)}{ping.avg_ms != null ? ` ${t("Ping: {ms} ms.", { ms: fmtInt(ping.avg_ms) })}` : ""}</Notice> : null}
                  </span>
                </li>
                <li className={inCoop ? "is-done" : ""}><span><strong>{t("Entra")}</strong> {t("con el botón de abajo. Ocaso descarga su partida y te mete en su mundo; tus partidas no se tocan.")}</span></li>
                <li className={connected ? "is-done" : ""}><span><strong>{t("Coge el otro personaje")}</strong> {t("que tu amigo y no lo cambies durante la partida.")}</span></li>
              </ol>
            )}
            <div className="row">
              <Button kind="primary" big onClick={play} busy={busy === "play"} disabled={running || busy !== null || (role === "join" && !cfg.host)}>
                {role === "host" ? t("abrir la partida") : t("entrar en su partida")}
              </Button>
            </div>
          </section>

          {inCoop ? (
            <dl className="readouts" aria-label={t("Estado del co-op")}>
              <Readout label={t("tu amigo")} value={fresh ? (connected ? fresh.peer_name || t("conectado") : t("esperando")) : t("arrancando")} live />
              <Readout label="ping" value={fresh?.rtt_ms != null ? `${fmtInt(fresh.rtt_ms)} ms` : t("sin dato")} />
              <Readout label={t("en el juego")} value={fresh?.natives_bound ? t("listo") : t("cargando")} />
            </dl>
          ) : null}
          <p className="muted">{t("Dentro del juego, la tecla")} <kbd>Insert</kbd> {t("abre el menú del co-op.")}</p>
        </>
      )}
    </div>
  );
}
