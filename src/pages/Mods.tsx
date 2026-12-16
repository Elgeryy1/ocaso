import { Fragment, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { ask } from "../confirm";
import { api, errText, fmtMB, ModsState } from "../api";
import { Button, Notice, PageHead, Skeleton, Toggle, useLoad } from "../ui";
import { t } from "../i18n";

export function Mods({ running }: { running: boolean }) {
  const { data, error, loading, reload } = useLoad<ModsState>(() => api.modsState());
  const [msg, setMsg] = useState<{ tone: "ok" | "error"; text: string } | null>(null);
  const [adding, setAdding] = useState(false);
  const [open1, setOpen1] = useState<string | null>(null);
  // Switches being saved: a second press while one is on its way is ignored.
  const [pending, setPending] = useState<Set<string>>(new Set());

  async function add(kind: "folder" | "files") {
    setMsg(null);
    const picked = kind === "folder"
      ? await open({ directory: true, title: t("Carpeta del mod (con su .dll o .asi)") })
      : await open({ multiple: true, title: t("Archivos del mod"), filters: [{ name: t("Mods de LarpCity"), extensions: ["dll", "asi", "ini", "json", "txt", "toml", "lua", "rhai"] }] });
    if (!picked) return;
    const sources = Array.isArray(picked) ? picked : [picked];
    setAdding(true);
    try {
      const info = await api.modsAdd(sources, null);
      setMsg({ tone: "ok", text: t("Añadido «{name}» ({n} archivos). Actívalo en el perfil donde lo quieras.", { name: info.name, n: info.files.length }) });
      reload();
    } catch (e) {
      setMsg({ tone: "error", text: t(errText(e)) });
    } finally {
      setAdding(false);
    }
  }

  async function toggle(id: string, profile: "main" | "sandbox" | "coop", on: boolean) {
    const key = `${id}:${profile}`;
    if (pending.has(key)) return;
    setPending((p) => new Set(p).add(key));
    try { await api.modsToggle(id, profile, on); reload(); } catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); }
    finally { setPending((p) => { const n = new Set(p); n.delete(key); return n; }); }
  }

  const openFolder = (which: string) => api.openFolder(which).catch((e) => setMsg({ tone: "error", text: t(errText(e)) }));

  async function remove(id: string, name: string) {
    const ok = await ask(t("Se borra la copia de «{name}» que guarda Ocaso y deja de cargarse en los dos perfiles. Los archivos originales que elegiste no se tocan.", { name }), { title: t("Quitar mod"), kind: "warning", okLabel: t("quitar"), cancelLabel: t("cancelar") });
    if (!ok) return;
    try { await api.modsRemove(id); reload(); } catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); }
  }

  return (
    <div className="page">
      <PageHead
        title={t("mods")}
        line={t("LarpCity carga los .dll y .asi de Larp\\mods. Antes de cada partida, Ocaso deja ahí solo los mods de ese perfil.")}
        actions={
          <div className="row">
            <Button onClick={() => add("folder")} busy={adding} disabled={running}>{t("añadir carpeta")}</Button>
            <Button kind="quiet" onClick={() => add("files")} disabled={running || adding}>{t("añadir archivos")}</Button>
          </div>
        }
      />
      {running ? <Notice tone="warn">{t("El juego está abierto: los cambios se aplican en la próxima partida.")}</Notice> : null}
      {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}
      {error ? <Notice tone="error">{t(error)}</Notice> : null}
      {loading && !data ? <Skeleton rows={4} /> : null}

      {data ? (
        data.library.length === 0 ? (
          <div className="empty empty--inline">
            <h2>{t("no hay mods todavía")}</h2>
            <p>{t("Añade la carpeta de un mod que hayas descargado de su fuente oficial. Ocaso guarda una copia, calcula su SHA-256 y no descarga nada por su cuenta.")}</p>
          </div>
        ) : (
          <table className="table">
            <thead>
              <tr><th scope="col">{t("Mod")}</th><th scope="col">{t("Archivos que carga")}</th><th scope="col">{t("Historia")}</th><th scope="col">{t("Sandbox")}</th><th scope="col">Online</th><th scope="col"><span className="visually-hidden">{t("Acciones")}</span></th></tr>
            </thead>
            <tbody>
              {data.library.map(({ info, main, sandbox, coop }) => (
                <Fragment key={info.id}>
                  <tr>
                    <th scope="row">
                      <span className="action__name">{info.name}</span>
                      <span className="action__hint">{t("añadido el {date}", { date: info.added })}</span>
                    </th>
                    <td><span className="readout-inline">{info.loadable.join(", ")}</span></td>
                    <td><Toggle id={`m-${info.id}-main`} label={t("historia")} ariaLabel={t("{mod} en {profile}", { mod: info.name, profile: t("historia") })} checked={main} onChange={(v) => toggle(info.id, "main", v)} /></td>
                    <td><Toggle id={`m-${info.id}-sb`} label={t("sandbox")} ariaLabel={t("{mod} en {profile}", { mod: info.name, profile: t("sandbox") })} checked={sandbox} onChange={(v) => toggle(info.id, "sandbox", v)} /></td>
                    <td><Toggle id={`m-${info.id}-co`} label="online" ariaLabel={t("{mod} en {profile}", { mod: info.name, profile: "online" })} checked={coop} onChange={(v) => toggle(info.id, "coop", v)} /></td>
                    <td className="cell-actions">
                      <Button kind="quiet" onClick={() => setOpen1(open1 === info.id ? null : info.id)}>{open1 === info.id ? t("ocultar") : t("archivos")}</Button>
                      <Button kind="quiet" onClick={() => remove(info.id, info.name)} disabled={running}>{t("quitar")}</Button>
                    </td>
                  </tr>
                  {open1 === info.id ? (
                    <tr className="subrow">
                      <td colSpan={6}>
                        <ul className="files">
                          {info.files.map((f) => (
                            <li key={f.path}><span>{f.path}</span><span className="muted">{fmtMB(f.size)}</span><code>{f.sha256}</code></li>
                          ))}
                        </ul>
                      </td>
                    </tr>
                  ) : null}
                </Fragment>
              ))}
            </tbody>
          </table>
        )
      ) : null}

      {data?.other_locations.length ? (
        <section className="group" aria-labelledby="mods-other">
          <h2 id="mods-other">{t("fuera del control de Ocaso")}</h2>
          <ul className="plain">
            {data.other_locations.map((o) => (
              <li key={o.path}><strong>{o.path}</strong>: {o.files.join(", ")}. {t(o.note)}.</li>
            ))}
          </ul>
        </section>
      ) : null}

      <section className="group" aria-labelledby="mods-trainer">
        <h2 id="mods-trainer">{t("mod menus para el sandbox")}</h2>
        <p className="group__line">
          {t("LarpCity no trae trainer propio: su opción LARP_TRAINER, que el launcher deja activada, solo comparte el mando con un menú externo. El proyecto no recomienda ningún mod menu ni da enlaces a ninguno. Si eliges uno, lee su código o su fuente, añádelo aquí y actívalo solo en el sandbox: así tus partidas de historia no lo cargan nunca.")}
        </p>
        <div className="row">
          <Button kind="quiet" onClick={() => openFolder("mod-library")}>{t("abrir la biblioteca de mods")}</Button>
          <Button kind="quiet" onClick={() => openFolder("mods")}>{t("abrir Larp\\mods")}</Button>
        </div>
      </section>
    </div>
  );
}
