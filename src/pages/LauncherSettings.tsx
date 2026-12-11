import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ask, open } from "@tauri-apps/plugin-dialog";
import { api, DiscordConfig, DiscordState, errText, OcasoRelease, Overview, PowerStatus } from "../api";
import { Button, Field, Notice, PageHead, Readout, Segmented, Select, Toggle } from "../ui";
import { ConsoleSetupSection } from "./ConsoleSetup";
import { SelfUpdate } from "../selfupdate";

export function LauncherSettings({ ov, refresh, su, onWizard }: { ov: Overview; refresh: () => void; su: SelfUpdate; onWizard: () => void }) {
  const [msg, setMsg] = useState<{ tone: "ok" | "error"; text: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const cfg = ov.config;

  async function pickRoot() {
    const dir = await open({ directory: true, title: "Carpeta Larp (la que tiene bin\\larp.exe)" });
    if (!dir || Array.isArray(dir)) return;
    try { await api.setConfig({ larp_root: dir }); setMsg({ tone: "ok", text: "Carpeta de LarpCity guardada." }); refresh(); }
    catch (e) { setMsg({ tone: "error", text: errText(e) }); }
  }

  async function set(patch: Parameters<typeof api.setConfig>[0]) {
    try { await api.setConfig(patch); refresh(); } catch (e) { setMsg({ tone: "error", text: errText(e) }); }
  }

  const [versions, setVersions] = useState<OcasoRelease[] | null>(null);
  const [versionsBusy, setVersionsBusy] = useState(false);

  async function loadVersions() {
    setVersionsBusy(true);
    try { setVersions((await api.ocasoVersions()).releases); }
    catch (e) { setMsg({ tone: "error", text: errText(e) }); }
    finally { setVersionsBusy(false); }
  }

  async function setChannel(ch: "estable" | "beta") {
    try {
      await api.ocasoSetChannel(ch);
      refresh();
      await su.checkNow();
    } catch (e) { setMsg({ tone: "error", text: errText(e) }); }
  }

  async function pickVersion(v: string) {
    const older = v.localeCompare(su.version, undefined, { numeric: true }) < 0;
    const ok = await ask(
      older
        ? `Vas a volver a la ${v}. Tus partidas, ports y ajustes se quedan, pero lo que llegó después (por ejemplo, partes de la tienda) no estará en esa versión. Puedes volver a la nueva desde aquí.`
        : `Se instala la ${v}. Ocaso se cerrará unos segundos y se abrirá con esa versión.`,
      { title: "Cambiar de versión", kind: older ? "warning" : "info", okLabel: "instalar", cancelLabel: "cancelar" },
    );
    if (ok) await su.installVersion(v);
  }

  async function shortcut() {
    setBusy(true);
    try { const p = await api.createShortcut(); setMsg({ tone: "ok", text: `Acceso directo creado: ${p}` }); }
    catch (e) { setMsg({ tone: "error", text: errText(e) }); }
    finally { setBusy(false); }
  }

  return (
    <div className="page">
      <PageHead title="ajustes" line="Cómo se ve Ocaso, sus actualizaciones y cómo se protegen tus partidas." />
      {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}
      {!ov.root_ok && ov.root_error ? <Notice tone="error">{ov.root_error}</Notice> : null}

      <section className="group" aria-labelledby="ls-mode">
        <h2 id="ls-mode">modo</h2>
        <Segmented name="modo" labelledBy="ls-mode" value={cfg.mode} onChange={(v) => set({ mode: v as "facil" | "experto" })}
          options={[{ value: "facil", label: "fácil" }, { value: "experto", label: "experto" }]} />
        <p className="group__line">{cfg.mode === "facil" ? "Solo lo necesario para jugar. El modo experto enseña todas las opciones: gráficos una a una, controles, mods, partidas, rendimiento y diagnóstico." : "Todas las opciones a la vista. El modo fácil deja solo jugar, co-op, ports, ayuda y ajustes."}</p>
        <div className="row"><Button kind="quiet" onClick={onWizard}>volver a hacer el asistente</Button></div>
      </section>

      <section className="group" aria-labelledby="ls-ocaso">
        <h2 id="ls-ocaso">Ocaso {su.version}</h2>
        <p className="group__line">Ocaso busca versiones nuevas en su página de GitHub al abrirse y te avisa arriba. Las descarga firmadas: si el archivo no es el original, no se instala.</p>
        <Segmented name="canal" labelledBy="ls-ocaso" value={cfg.channel ?? "estable"} onChange={(v) => setChannel(v as "estable" | "beta")}
          options={[{ value: "estable", label: "estable" }, { value: "beta", label: "beta" }]} />
        <p className="muted">{(cfg.channel ?? "estable") === "beta" ? "Beta: recibes las novedades antes, para probarlas. Pueden fallar; puedes volver a una estable aquí abajo cuando quieras." : "Estable: solo versiones ya probadas."}</p>
        <div className="row">
          <Button onClick={su.checkNow} busy={su.checking}>buscar actualización</Button>
          {su.update ? <Button kind="primary" onClick={su.install} busy={su.installing === su.update.version} disabled={!!ov.running_pid || !!su.installing}>instalar {su.update.version}{su.update.beta ? " (beta)" : ""}</Button> : null}
          <Button kind="quiet" onClick={loadVersions} busy={versionsBusy}>{versions ? "volver a mirar las versiones" : "ver todas las versiones"}</Button>
        </div>
        {!su.checking && !su.update && su.version && !su.error ? <p className="muted">Tienes la última versión de tu canal.</p> : null}
        {su.error ? <Notice tone="warn">{su.error}</Notice> : null}
        {su.installing ? <p className="muted" role="status">Instalando la {su.installing}{su.progress?.total ? ` (${Math.round((su.progress.done / su.progress.total) * 100)} %)` : ""}… Ocaso se cerrará y se abrirá con esa versión.</p> : null}
        {versions ? (
          <ul className="versions" aria-label="Versiones de Ocaso">
            {versions.map((r) => {
              const here = r.version === su.version;
              return (
                <li key={r.version} className="row">
                  <strong>{r.version}</strong>
                  {r.beta ? <span className="pill">beta</span> : <span className="pill pill--ok">estable</span>}
                  <span className="muted">{r.date}</span>
                  {here ? <span className="pill">la que tienes</span> : (
                    <Button kind="quiet" onClick={() => pickVersion(r.version)} busy={su.installing === r.version} disabled={!!ov.running_pid || !!su.installing}>instalar esta</Button>
                  )}
                </li>
              );
            })}
          </ul>
        ) : null}
      </section>

      <section className="group" aria-labelledby="ls-root">
        <h2 id="ls-root">LarpCity en uso</h2>
        <dl className="readouts readouts--wide">
          <Readout label="carpeta" value={cfg.larp_root || "sin elegir"} />
          <Readout label="versión" value={ov.build_line || "desconocida"} />
          <Readout label="juego" value={ov.game_dir || "sin configurar"} />
        </dl>
        <div className="row">
          <a className="btn btn--secondary" href="#ports"><span>cambiar en ports</span></a>
          {cfg.mode === "experto" ? <Button kind="quiet" onClick={pickRoot}>elegir carpeta a mano</Button> : null}
          {ov.root_ok ? <Button kind="quiet" onClick={() => api.openFolder("root")}>abrir</Button> : null}
          {ov.root_ok ? <Button kind="quiet" onClick={() => api.openFolder("game")}>abrir carpeta del juego</Button> : null}
        </div>
      </section>

      <section className="group" aria-labelledby="ls-safe">
        <h2 id="ls-safe">copias de seguridad</h2>
        <div className="stack">
          <Toggle id="ls-backup" label="copiar las partidas del perfil antes de cada partida" checked={cfg.backup_before_launch} onChange={(v) => set({ backup_before_launch: v })} />
          <Field label="Copias automáticas que se guardan por perfil" htmlFor="ls-keep" hint="Las manuales no se borran nunca solas.">
            <Select id="ls-keep" value={String(cfg.keep_auto_backups)} options={["5", "10", "20", "30"]} labels={(v) => `${v} copias`}
              onChange={(v) => set({ keep_auto_backups: parseInt(v) })} />
          </Field>
          <p className="group__line">Antes de cambiar settings.ini, options.ini o controls.ini, Ocaso guarda el archivo anterior en enhanced\backups\config. La caché de shaders y pipelines no se toca nunca.</p>
          <div className="row"><Button kind="quiet" onClick={() => api.openFolder("backups")} disabled={!ov.root_ok}>abrir copias</Button></div>
        </div>
      </section>

      <LaptopSection on={cfg.laptop_mode} refresh={refresh} />
      <DiscordSection />

      {ov.console_mode ? null : <ConsoleSetupSection running={!!ov.running_pid} />}

      <section className="group" aria-labelledby="ls-shortcut">
        <h2 id="ls-shortcut">escritorio</h2>
        <p className="group__line">Crea «Ocaso» en tu escritorio.</p>
        <div className="row"><Button onClick={shortcut} busy={busy}>crear acceso directo</Button></div>
      </section>
    </div>
  );
}

function LaptopSection({ on, refresh }: { on: boolean; refresh: () => void }) {
  const [st, setSt] = useState<PowerStatus | null>(null);
  useEffect(() => { api.powerStatus().then(setSt).catch(() => setSt(null)); }, [on]);
  return (
    <section className="group" aria-labelledby="ls-laptop">
      <h2 id="ls-laptop">portátil</h2>
      <p className="group__line">Con batería, el juego arranca con el perfil rendimiento y en Series S. Al jugar con el cargador vuelve tu configuración, y si la gráfica pasa de 87 °C Ocaso te avisa.</p>
      <div className="stack">
        <Toggle id="ls-laptop-on" label="modo portátil" checked={on !== false} onChange={(v) => api.setConfig({ laptop_mode: v }).then(refresh)} />
        {st ? (
          <p className="muted">
            {st.battery ? (st.on_battery ? `Ahora vas con batería${st.percent != null ? ` (${st.percent} %)` : ""}.` : `Ahora estás con el cargador${st.percent != null ? ` (${st.percent} %)` : ""}.`) : "Este PC no tiene batería: el modo portátil no hará nada."}
            {st.gpu_temp != null ? ` Gráfica a ${Math.round(st.gpu_temp)} °C.` : ""}
            {st.saved ? " Tu configuración de gráficos está guardada aparte hasta que juegues con el cargador." : ""}
          </p>
        ) : null}
      </div>
    </section>
  );
}

function DiscordSection() {
  const [st, setSt] = useState<DiscordState | null>(null);
  const [id, setId] = useState("");
  const [err, setErr] = useState<string | null>(null);
  const load = () => api.discordState().then((s) => { setSt(s); setId((cur) => cur || s.config.app_id); }).catch(() => undefined);
  useEffect(() => { load(); const t = window.setInterval(load, 4000); return () => window.clearInterval(t); }, []);
  if (!st) return null;
  const save = (patch: Partial<DiscordConfig>) => api.discordSet({ ...st.config, ...patch }).then(() => { setErr(null); load(); }).catch((e) => setErr(errText(e)));
  return (
    <section className="group" aria-labelledby="ls-discord">
      <h2 id="ls-discord">Discord</h2>
      <p className="group__line">Tus amigos ven en Discord a qué port juegas y desde cuándo. Hace falta la app de Discord para PC abierta (en el navegador no sale): Ocaso habla solo con ella.</p>
      {err ? <Notice tone="error">{err}</Notice> : null}
      <div className="stack">
        <Toggle id="ls-discord-on" label="mostrar en Discord a qué juego" checked={st.config.enabled} onChange={(v) => save({ enabled: v })} />
        <details>
          <summary>usar otra aplicación de Discord</summary>
          <Field label="ID de aplicación de Discord" htmlFor="ls-discord-id" hint="Vacío: sale «Ocaso». Con el ID de otra aplicación de discord.com/developers, sale su nombre.">
            <div className="row">
              <input id="ls-discord-id" className="input" inputMode="numeric" value={id} maxLength={24} onChange={(e) => setId(e.target.value.replace(/\D/g, ""))} />
              <Button onClick={() => save({ app_id: id })} disabled={id === st.config.app_id}>guardar</Button>
              <Button kind="quiet" onClick={() => openUrl("https://discord.com/developers/applications")}>abrir Discord Developers</Button>
            </div>
          </Field>
        </details>
        <Toggle id="ls-discord-join" label="dejar que mis amigos se unan a mi co-op desde Discord" checked={st.config.allow_join} onChange={(v) => save({ allow_join: v })} />
        <p className="muted">Si lo activas y eres el anfitrión, Discord da tu invitación (tu dirección y la clave de la partida) solo a quien pulse «Unirse». A tu amigo le tiene que funcionar Ocaso abierto con Discord. En pruebas.</p>
        {st.config.enabled && st.status ? <p className="muted">Estado: {st.status}.</p> : null}
      </div>
    </section>
  );
}
