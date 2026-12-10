import { Fragment, useState } from "react";
import { ask, open } from "@tauri-apps/plugin-dialog";
import { api, errText, fmtMB, ModsState } from "../api";
import { Button, Notice, PageHead, Skeleton, Toggle, useLoad } from "../ui";

export function Mods({ running }: { running: boolean }) {
  const { data, error, loading, reload } = useLoad<ModsState>(() => api.modsState());
  const [msg, setMsg] = useState<{ tone: "ok" | "error"; text: string } | null>(null);
  const [adding, setAdding] = useState(false);
  const [open1, setOpen1] = useState<string | null>(null);

  async function add(kind: "folder" | "files") {
    setMsg(null);
    const picked = kind === "folder"
      ? await open({ directory: true, title: "Carpeta del mod (con su .dll o .asi)" })
      : await open({ multiple: true, title: "Archivos del mod", filters: [{ name: "Mods de LarpCity", extensions: ["dll", "asi", "ini", "json", "txt", "toml", "lua", "rhai"] }] });
    if (!picked) return;
    const sources = Array.isArray(picked) ? picked : [picked];
    setAdding(true);
    try {
      const info = await api.modsAdd(sources, null);
      setMsg({ tone: "ok", text: `Añadido «${info.name}» (${info.files.length} archivos). Actívalo en el perfil donde lo quieras.` });
      reload();
    } catch (e) {
      setMsg({ tone: "error", text: errText(e) });
    } finally {
      setAdding(false);
    }
  }

  async function toggle(id: string, profile: "main" | "sandbox" | "coop", on: boolean) {
    try { await api.modsToggle(id, profile, on); reload(); } catch (e) { setMsg({ tone: "error", text: errText(e) }); }
  }

  async function remove(id: string, name: string) {
    const ok = await ask(`Se borra la copia de «${name}» que guarda Ocaso y deja de cargarse en los dos perfiles. Los archivos originales que elegiste no se tocan.`, { title: "Quitar mod", kind: "warning", okLabel: "quitar", cancelLabel: "cancelar" });
    if (!ok) return;
    try { await api.modsRemove(id); reload(); } catch (e) { setMsg({ tone: "error", text: errText(e) }); }
  }

  return (
    <div className="page">
      <PageHead
        title="mods"
        line="LarpCity carga los .dll y .asi de Larp\mods. Antes de cada partida, Ocaso deja ahí solo los mods de ese perfil."
        actions={
          <div className="row">
            <Button onClick={() => add("folder")} busy={adding} disabled={running}>añadir carpeta</Button>
            <Button kind="quiet" onClick={() => add("files")} disabled={running || adding}>añadir archivos</Button>
          </div>
        }
      />
      {running ? <Notice tone="warn">El juego está abierto: los cambios se aplican en la próxima partida.</Notice> : null}
      {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}
      {error ? <Notice tone="error">{error}</Notice> : null}
      {loading && !data ? <Skeleton rows={4} /> : null}

      {data ? (
        data.library.length === 0 ? (
          <div className="empty empty--inline">
            <h2>no hay mods todavía</h2>
            <p>Añade la carpeta de un mod que hayas descargado de su fuente oficial. Ocaso guarda una copia, calcula su SHA-256 y no descarga nada por su cuenta.</p>
          </div>
        ) : (
          <table className="table">
            <thead>
              <tr><th scope="col">Mod</th><th scope="col">Archivos que carga</th><th scope="col">Historia</th><th scope="col">Sandbox</th><th scope="col">Co-op</th><th scope="col"><span className="visually-hidden">Acciones</span></th></tr>
            </thead>
            <tbody>
              {data.library.map(({ info, main, sandbox, coop }) => (
                <Fragment key={info.id}>
                  <tr>
                    <th scope="row">
                      <span className="action__name">{info.name}</span>
                      <span className="action__hint">añadido el {info.added}</span>
                    </th>
                    <td><span className="readout-inline">{info.loadable.join(", ")}</span></td>
                    <td><Toggle id={`m-${info.id}-main`} label="historia" checked={main} onChange={(v) => toggle(info.id, "main", v)} /></td>
                    <td><Toggle id={`m-${info.id}-sb`} label="sandbox" checked={sandbox} onChange={(v) => toggle(info.id, "sandbox", v)} /></td>
                    <td><Toggle id={`m-${info.id}-co`} label="co-op" checked={coop} onChange={(v) => toggle(info.id, "coop", v)} /></td>
                    <td className="cell-actions">
                      <Button kind="quiet" onClick={() => setOpen1(open1 === info.id ? null : info.id)}>{open1 === info.id ? "ocultar" : "archivos"}</Button>
                      <Button kind="quiet" onClick={() => remove(info.id, info.name)} disabled={running}>quitar</Button>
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
          <h2 id="mods-other">fuera del control de Ocaso</h2>
          <ul className="plain">
            {data.other_locations.map((o) => (
              <li key={o.path}><strong>{o.path}</strong>: {o.files.join(", ")}. {o.note}.</li>
            ))}
          </ul>
        </section>
      ) : null}

      <section className="group" aria-labelledby="mods-trainer">
        <h2 id="mods-trainer">mod menus para el sandbox</h2>
        <p className="group__line">
          LarpCity no trae trainer propio: su opción LARP_TRAINER, que el launcher deja activada, solo comparte el mando con un menú externo. El proyecto no recomienda ningún mod menu ni da enlaces a ninguno. Si eliges uno, lee su código o su fuente, añádelo aquí y actívalo solo en el sandbox: así tus partidas de historia no lo cargan nunca.
        </p>
        <div className="row">
          <Button kind="quiet" onClick={() => api.openFolder("mod-library")}>abrir la biblioteca de mods</Button>
          <Button kind="quiet" onClick={() => api.openFolder("mods")}>abrir Larp\mods</Button>
        </div>
      </section>
    </div>
  );
}
