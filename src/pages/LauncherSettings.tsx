import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { open } from "@tauri-apps/plugin-dialog";
import { ask } from "../confirm";
import { api, DiscordConfig, DiscordState, errText, OcasoRelease, Overview, PowerStatus } from "../api";
import { Button, Field, Notice, PageHead, Readout, Segmented, Select, Toggle } from "../ui";
import { ConsoleSetupSection } from "./ConsoleSetup";
import { SelfUpdate } from "../selfupdate";
import { Lang, LANGS, lang, setLang, t } from "../i18n";
import { getSky, setSkyAnimated, setThemePref, subscribeSky, THEME_PREFS, ThemePref } from "../sky";

export const THEME_LABEL: Record<ThemePref, string> = { auto: t("según la hora"), claro: t("claro"), oscuro: t("oscuro"), sistema: t("según Windows") };

export function LauncherSettings({ ov, refresh, su, onWizard }: { ov: Overview; refresh: () => void; su: SelfUpdate; onWizard: () => void }) {
  const [msg, setMsg] = useState<{ tone: "ok" | "error"; text: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const cfg = ov.config;
  const sky = useSyncExternalStore(subscribeSky, getSky);

  async function pickRoot() {
    const dir = await open({ directory: true, title: t("Carpeta Larp (la que tiene bin\\larp.exe)") });
    if (!dir || Array.isArray(dir)) return;
    try { await api.setConfig({ larp_root: dir }); setMsg({ tone: "ok", text: t("Carpeta de LarpCity guardada.") }); refresh(); }
    catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); }
  }

  async function set(patch: Parameters<typeof api.setConfig>[0]) {
    try { await api.setConfig(patch); refresh(); } catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); }
  }

  const [versions, setVersions] = useState<OcasoRelease[] | null>(null);
  const [versionsBusy, setVersionsBusy] = useState(false);

  async function loadVersions() {
    setVersionsBusy(true);
    try { setVersions((await api.ocasoVersions()).releases); }
    catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); }
    finally { setVersionsBusy(false); }
  }

  async function setChannel(ch: "estable" | "beta") {
    try {
      await api.ocasoSetChannel(ch);
      refresh();
      await su.checkNow();
    } catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); }
  }

  async function pickVersion(v: string) {
    const older = v.localeCompare(su.version, undefined, { numeric: true }) < 0;
    const ok = await ask(
      older
        ? t("Vas a volver a la {v}. Tus partidas, ports y ajustes se quedan, pero lo que llegó después (por ejemplo, partes de la tienda) no estará en esa versión. Puedes volver a la nueva desde aquí.", { v })
        : t("Se instala la {v}. Ocaso se cerrará unos segundos y se abrirá con esa versión.", { v }),
      { title: t("Cambiar de versión"), kind: older ? "warning" : "info", okLabel: t("instalar"), cancelLabel: t("cancelar") },
    );
    if (ok) await su.installVersion(v);
  }

  // Opening a folder can fail (it was moved, Explorer refused): say so instead of doing nothing.
  const openFolder = (which: string) => api.openFolder(which).catch((e) => setMsg({ tone: "error", text: t(errText(e)) }));

  async function shortcut() {
    setBusy(true);
    try { const p = await api.createShortcut(); setMsg({ tone: "ok", text: t("Acceso directo creado: {path}", { path: p }) }); }
    catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); }
    finally { setBusy(false); }
  }

  return (
    <div className="page">
      <PageHead title="Ocaso" />
      {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}
      {!ov.root_ok && ov.root_error ? <Notice tone="error">{t(ov.root_error)}</Notice> : null}

      <section className="group" aria-labelledby="ls-you">
        <h2 id="ls-you">{t("Ocaso a tu gusto")}</h2>
        <div className="prefs">
          <div className="prefs__row">
            <span id="ls-lang">{t("idioma")}</span>
            <Segmented name="idioma" labelledBy="ls-lang" value={lang} onChange={(v) => setLang(v as Lang)}
              options={LANGS.map((l) => ({ value: l.id, label: l.name }))} />
            <p className="field__hint">{t("Cambia el idioma de Ocaso. Los mods de la tienda se describen en español o en inglés.")}</p>
          </div>
          <div className="prefs__row">
            <span id="ls-mode">{t("modo")}</span>
            <Segmented name="modo" labelledBy="ls-mode" value={cfg.mode} onChange={(v) => set({ mode: v as "facil" | "experto" })}
              options={[{ value: "facil", label: t("fácil") }, { value: "experto", label: t("experto") }]} />
            <p className="field__hint">{cfg.mode === "facil" ? t("Solo lo necesario para jugar. El modo experto añade pestañas en cada sección: gráficos uno a uno, controles, rendimiento, diagnóstico, copias y componentes.") : t("Todas las pestañas a la vista. El modo fácil deja en cada sección solo lo necesario.")}</p>
          </div>
          <div className="prefs__row">
            <span id="ls-theme">{t("tema")}</span>
            <Segmented name="tema" labelledBy="ls-theme" value={sky.pref} onChange={(v) => setThemePref(v as ThemePref)}
              options={THEME_PREFS.map((p) => ({ value: p, label: THEME_LABEL[p] }))} />
            <p className="field__hint">{t("Según la hora: claro por la mañana y por la tarde, oscuro al caer el sol y de noche. El cielo de fondo sigue siempre la hora.")}</p>
          </div>
          <div className="prefs__row">
            <span>{t("fondo")}</span>
            <Toggle id="ls-motion" label={t("cielo animado (sol, estrellas y mar)")} checked={sky.animated} onChange={setSkyAnimated} />
          </div>
        </div>
        <div className="row"><Button kind="quiet" onClick={onWizard}>{t("volver a hacer el asistente")}</Button></div>
      </section>

      <section className="group" aria-labelledby="ls-ocaso">
        <h2 id="ls-ocaso">Ocaso {su.version}</h2>
        <p className="group__line">{t("Ocaso busca versiones nuevas en su página de GitHub al abrirse y te avisa arriba. Las descarga firmadas: si el archivo no es el original, no se instala.")}</p>
        <Segmented name="canal" labelledBy="ls-ocaso" value={cfg.channel ?? "estable"} onChange={(v) => setChannel(v as "estable" | "beta")}
          options={[{ value: "estable", label: t("estable") }, { value: "beta", label: "beta" }]} />
        <p className="muted">{(cfg.channel ?? "estable") === "beta" ? t("Beta: recibes las novedades antes, para probarlas. Pueden fallar; puedes volver a una estable aquí abajo cuando quieras.") : t("Estable: solo versiones ya probadas.")}</p>
        <div className="row">
          <Button onClick={su.checkNow} busy={su.checking}>{t("buscar actualización")}</Button>
          {su.update ? <Button kind="primary" onClick={su.install} busy={su.installing === su.update.version} disabled={!!ov.running_pid || !!su.installing}>{t("instalar {version}", { version: su.update.version + (su.update.beta ? " (beta)" : "") })}</Button> : null}
          <Button kind="quiet" onClick={loadVersions} busy={versionsBusy}>{versions ? t("volver a mirar las versiones") : t("ver todas las versiones")}</Button>
        </div>
        {su.checked && !su.checking && !su.update && su.version && !su.error ? <p className="muted">{t("Tienes la última versión de tu canal.")}</p> : null}
        {su.error ? <Notice tone="warn">{t(su.error)}</Notice> : null}
        {su.installing ? <p className="muted" role="status">{su.progress?.total
          ? t("Instalando la {version} ({pct} %)… Ocaso se cerrará y se abrirá con esa versión.", { version: su.installing, pct: Math.round((su.progress.done / su.progress.total) * 100) })
          : t("Instalando la {version}… Ocaso se cerrará y se abrirá con esa versión.", { version: su.installing })}</p> : null}
        {versions ? (
          <ul className="versions" aria-label={t("Versiones de Ocaso")}>
            {versions.map((r) => {
              const here = r.version === su.version;
              return (
                <li key={r.version} className="row">
                  <strong>{r.version}</strong>
                  {r.beta ? <span className="pill">beta</span> : <span className="pill pill--ok">{t("estable")}</span>}
                  <span className="muted">{r.date}</span>
                  {here ? <span className="pill">{t("la que tienes")}</span> : (
                    <Button kind="quiet" onClick={() => pickVersion(r.version)} busy={su.installing === r.version} disabled={!!ov.running_pid || !!su.installing}>{t("instalar esta")}</Button>
                  )}
                </li>
              );
            })}
          </ul>
        ) : null}
      </section>

      <section className="group" aria-labelledby="ls-root">
        <h2 id="ls-root">{t("LarpCity en uso")}</h2>
        <dl className="readouts readouts--wide">
          <Readout label={t("carpeta")} value={cfg.larp_root || t("sin elegir")} />
          <Readout label={t("versión")} value={ov.build_line || t("desconocida")} />
          <Readout label={t("juego")} value={ov.game_dir || t("sin configurar")} />
        </dl>
        <div className="row">
          <a className="btn btn--secondary" href="#ports"><span>{t("cambiar en ports")}</span></a>
          {cfg.mode === "experto" ? <Button kind="quiet" onClick={pickRoot}>{t("elegir carpeta a mano")}</Button> : null}
          {ov.root_ok ? <Button kind="quiet" onClick={() => openFolder("root")}>{t("abrir")}</Button> : null}
          {ov.root_ok ? <Button kind="quiet" onClick={() => openFolder("game")}>{t("abrir carpeta del juego")}</Button> : null}
        </div>
      </section>

      <section className="group" aria-labelledby="ls-safe">
        <h2 id="ls-safe">{t("copias de seguridad")}</h2>
        <div className="stack">
          <Toggle id="ls-backup" label={t("copiar las partidas del perfil antes de cada partida")} checked={cfg.backup_before_launch} onChange={(v) => set({ backup_before_launch: v })} />
          <Field label={t("Copias automáticas que se guardan por perfil")} htmlFor="ls-keep" hint={t("Las manuales no se borran nunca solas.")}>
            <Select id="ls-keep" value={String(cfg.keep_auto_backups)} options={["5", "10", "20", "30"]} labels={(v) => t("{n} copias", { n: v })}
              onChange={(v) => set({ keep_auto_backups: parseInt(v) })} />
          </Field>
          <p className="group__line">{t("Antes de cambiar settings.ini, options.ini o controls.ini, Ocaso guarda el archivo anterior en enhanced\\backups\\config. La caché de shaders y pipelines no se toca nunca.")}</p>
          <div className="row"><Button kind="quiet" onClick={() => openFolder("backups")} disabled={!ov.root_ok}>{t("abrir copias")}</Button></div>
        </div>
      </section>

      <LaptopSection on={cfg.laptop_mode} refresh={refresh} />
      <DiscordSection />

      {ov.console_mode ? null : <ConsoleSetupSection running={!!ov.running_pid} />}

      <section className="group" aria-labelledby="ls-shortcut">
        <h2 id="ls-shortcut">{t("escritorio")}</h2>
        <p className="group__line">{t("Crea «Ocaso» en tu escritorio.")}</p>
        <div className="row"><Button onClick={shortcut} busy={busy}>{t("crear acceso directo")}</Button></div>
      </section>
    </div>
  );
}

function LaptopSection({ on, refresh }: { on: boolean; refresh: () => void }) {
  const [st, setSt] = useState<PowerStatus | null>(null);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => { api.powerStatus().then(setSt).catch(() => setSt(null)); }, [on]);
  return (
    <section className="group" aria-labelledby="ls-laptop">
      <h2 id="ls-laptop">{t("portátil")}</h2>
      <p className="group__line">{t("Con batería, el juego arranca con el perfil rendimiento y en Series S. Al jugar con el cargador vuelve tu configuración, y si la gráfica pasa de 87 °C Ocaso te avisa.")}</p>
      {err ? <Notice tone="error">{err}</Notice> : null}
      <div className="stack">
        <Toggle id="ls-laptop-on" label={t("modo portátil")} checked={on !== false}
          onChange={(v) => api.setConfig({ laptop_mode: v }).then(() => { setErr(null); refresh(); }).catch((e) => setErr(t(errText(e))))} />
        {st ? (
          <p className="muted">
            {[
              st.battery
                ? (st.on_battery
                  ? (st.percent != null ? t("Ahora vas con batería ({pct} %).", { pct: st.percent }) : t("Ahora vas con batería."))
                  : (st.percent != null ? t("Ahora estás con el cargador ({pct} %).", { pct: st.percent }) : t("Ahora estás con el cargador.")))
                : t("Este PC no tiene batería: el modo portátil no hará nada."),
              st.gpu_temp != null ? t("Gráfica a {temp} °C.", { temp: Math.round(st.gpu_temp) }) : "",
              st.saved ? t("Tu configuración de gráficos está guardada aparte hasta que juegues con el cargador.") : "",
            ].filter(Boolean).join(" ")}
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
  // The field takes the saved ID once; after that it is the player's, even empty.
  const filled = useRef(false);
  const load = () => api.discordState().then((s) => {
    setSt(s);
    if (!filled.current) { filled.current = true; setId(s.config.app_id); }
  }).catch(() => undefined);
  useEffect(() => { load(); const t = window.setInterval(load, 4000); return () => window.clearInterval(t); }, []);
  if (!st) return null;
  const save = (patch: Partial<DiscordConfig>) => api.discordSet({ ...st.config, ...patch }).then(() => { setErr(null); load(); }).catch((e) => setErr(t(errText(e))));
  return (
    <section className="group" aria-labelledby="ls-discord">
      <h2 id="ls-discord">Discord</h2>
      <p className="group__line">{t("Tus amigos ven en Discord a qué port juegas y desde cuándo. Hace falta la app de Discord para PC abierta (en el navegador no sale): Ocaso habla solo con ella.")}</p>
      {err ? <Notice tone="error">{err}</Notice> : null}
      <div className="stack">
        <Toggle id="ls-discord-on" label={t("mostrar en Discord a qué juego")} checked={st.config.enabled} onChange={(v) => save({ enabled: v })} />
        <details>
          <summary>{t("usar otra aplicación de Discord")}</summary>
          <Field label={t("ID de aplicación de Discord")} htmlFor="ls-discord-id" hint={t("Vacío: sale «Ocaso». Con el ID de otra aplicación de discord.com/developers, sale su nombre.")}>
            <div className="row">
              <input id="ls-discord-id" className="input" inputMode="numeric" value={id} maxLength={24} onChange={(e) => setId(e.target.value.replace(/\D/g, ""))} />
              <Button onClick={() => save({ app_id: id })} disabled={id === st.config.app_id}>{t("guardar")}</Button>
              <Button kind="quiet" onClick={() => openUrl("https://discord.com/developers/applications").catch((e) => setErr(t(errText(e))))}>{t("abrir Discord Developers")}</Button>
            </div>
          </Field>
        </details>
        {st.config.enabled && st.status ? <p className="muted">{t("Estado: {status}.", { status: t(st.status) })}</p> : null}
      </div>
    </section>
  );
}
