import { useState } from "react";
import { ask, open } from "@tauri-apps/plugin-dialog";
import { api, PROFILE_LABEL, Backup, errText, fmtMB, Overview, ProfileKey, Slot } from "../api";
import { Button, Field, Notice, PageHead, Segmented, Skeleton, useLoad } from "../ui";

const KIND: Record<string, string> = { partida: "partida", perfil: "perfil del jugador", ajustes: "ajustes del juego", otro: "otro" };

export function Saves({ ov, refresh }: { ov: Overview; refresh: () => void }) {
  const [profile, setProfile] = useState<ProfileKey>("main");
  const running = !!ov.running_pid;
  const slots = useLoad<Slot[]>(() => api.listSlots(profile), [profile]);
  const backups = useLoad<Backup[]>(() => api.listBackups(profile), [profile]);
  const [label, setLabel] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [msg, setMsg] = useState<{ tone: "ok" | "error"; text: string } | null>(null);

  async function backupNow() {
    setBusy("backup");
    setMsg(null);
    try {
      const b = await api.backupNow(profile, label);
      setMsg(b ? { tone: "ok", text: `Copia creada: ${b.name}.` } : { tone: "error", text: "No hay partidas que copiar en este perfil." });
      setLabel("");
      backups.reload();
    } catch (e) {
      setMsg({ tone: "error", text: errText(e) });
    } finally {
      setBusy(null);
    }
  }

  async function restore(b: Backup) {
    const ok = await ask(
      `Las partidas actuales de ${PROFILE_LABEL[profile]} se guardan antes en una copia «antes de restaurar» y después se sustituyen por las de ${b.created}.`,
      { title: "Restaurar partidas", kind: "warning", okLabel: "restaurar", cancelLabel: "cancelar" },
    );
    if (!ok) return;
    setBusy(b.file);
    try {
      const before = await api.restoreBackup(profile, b.file);
      setMsg({ tone: "ok", text: `Restaurado. Tus partidas anteriores están en ${before || "la copia previa"}.` });
      slots.reload();
      backups.reload();
    } catch (e) {
      setMsg({ tone: "error", text: errText(e) });
    } finally {
      setBusy(null);
    }
  }

  async function remove(b: Backup) {
    const ok = await ask(`Se borra para siempre la copia ${b.name}. Tus partidas actuales no cambian.`, { title: "Borrar copia", kind: "warning", okLabel: "borrar", cancelLabel: "cancelar" });
    if (!ok) return;
    try { await api.deleteBackup(profile, b.file); backups.reload(); } catch (e) { setMsg({ tone: "error", text: errText(e) }); }
  }

  async function importZip() {
    setMsg(null);
    const file = await open({ multiple: false, directory: false, title: "Zip con partidas del juego", filters: [{ name: "Zip", extensions: ["zip"] }] });
    if (!file || Array.isArray(file)) return;
    setBusy("import");
    try {
      const info = await api.inspectImport(file);
      const who = PROFILE_LABEL[profile];
      const list = info.partidas.length ? info.partidas.slice(0, 8).join(", ") + (info.partidas.length > 8 ? ` y ${info.partidas.length - 8} más` : "") : "ninguna partida de historia";
      const ok = await ask(
        `El zip trae ${info.partidas.length} ${info.partidas.length === 1 ? "partida" : "partidas"} (${list})${info.has_profile ? " y un perfil de jugador" : ""}, ${fmtMB(info.size)} en ${info.files} archivos.\n\nSe añaden a ${who}: solo se sustituyen las ranuras con el mismo número; tu perfil, tus ajustes y el resto de partidas se quedan. Antes se guarda todo en una copia «antes de importar», que puedes restaurar aquí mismo.`,
        { title: `Importar partidas en ${who}`, kind: "warning", okLabel: "importar", cancelLabel: "cancelar" },
      );
      if (!ok) return;
      const before = await api.importSaves(profile, file);
      setMsg({ tone: "ok", text: `Importadas en ${who}.${before ? ` Tus partidas anteriores están en la copia ${before}.` : ""}` });
      slots.reload();
      backups.reload();
      refresh();
    } catch (e) {
      setMsg({ tone: "error", text: errText(e) });
    } finally {
      setBusy(null);
    }
  }

  async function copyToSandbox() {
    const ok = await ask("El sandbox recibe una copia de tus partidas de historia. Si ya tenía partidas, antes se guardan en una copia.", { title: "Copiar a sandbox", okLabel: "copiar", cancelLabel: "cancelar" });
    if (!ok) return;
    setBusy("copy");
    try { const r = await api.initSandbox(true); setMsg({ tone: "ok", text: `Sandbox actualizado: ${r || "listo"}.` }); refresh(); } catch (e) { setMsg({ tone: "error", text: errText(e) }); } finally { setBusy(null); }
  }

  return (
    <div className="page">
      <PageHead
        title="partidas"
        line="Las ranuras se leen de la cabecera de cada guardado. Las copias van a Larp\enhanced\backups y nunca tocan la caché."
        actions={
          <Segmented name="perfil" value={profile} onChange={(v) => setProfile(v as ProfileKey)}
            options={[{ value: "main", label: "historia" }, { value: "sandbox", label: "sandbox" }, { value: "coop", label: "co-op" }]} />
        }
      />
      {running ? <Notice tone="warn">El juego está abierto: puedes hacer copias, pero restaurar espera a que lo cierres.</Notice> : null}
      {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}

      <section className="group" aria-labelledby="sv-slots">
        <h2 id="sv-slots">ranuras</h2>
        {slots.error ? <Notice tone="error">{slots.error}</Notice> : null}
        {slots.loading && !slots.data ? <Skeleton rows={5} /> : null}
        {slots.data && slots.data.length === 0 ? (
          <div className="empty empty--inline">
            <h3>sin partidas en este perfil</h3>
            <p>{profile === "sandbox" ? (ov.sandbox_ready ? "Juega en sandbox para crear una, o copia aquí las de historia." : "Prepara el sandbox desde jugar.") : profile === "coop" ? (ov.coop_ready ? "Juega en co-op, o al unirte recibirás la partida del anfitrión." : "Prepara el perfil co-op desde co-op.") : "Guarda una partida en el juego y aparecerá aquí."}</p>
            {profile === "sandbox" && ov.sandbox_ready ? <Button onClick={copyToSandbox} busy={busy === "copy"} disabled={running}>copiar partidas de historia</Button> : null}
          </div>
        ) : null}
        {slots.data && slots.data.length > 0 ? (
          <table className="table">
            <thead><tr><th scope="col">Nombre</th><th scope="col">Tipo</th><th scope="col">Guardado</th><th scope="col" className="num">Tamaño</th></tr></thead>
            <tbody>
              {slots.data.map((s) => (
                <tr key={s.id}>
                  <th scope="row"><span className="action__name">{s.name || s.id}</span><span className="action__hint">{s.id}, {s.version}</span></th>
                  <td>{KIND[s.kind] ?? s.kind}</td>
                  <td className="num">{s.modified}</td>
                  <td className="num">{fmtMB(s.size)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        ) : null}
        <div className="row">
          <Button onClick={importZip} busy={busy === "import"} disabled={running || (profile === "sandbox" && !ov.sandbox_ready) || (profile === "coop" && !ov.coop_ready)}>importar .zip</Button>
          <Button kind="quiet" onClick={() => api.openFolder(`saves-${profile}`)}>abrir carpeta</Button>
          {profile === "sandbox" && ov.sandbox_ready && slots.data?.length ? (
            <Button kind="quiet" onClick={copyToSandbox} busy={busy === "copy"} disabled={running}>volver a copiar las de historia</Button>
          ) : null}
        </div>
      </section>

      <section className="group" aria-labelledby="sv-backups">
        <div className="group__head">
          <h2 id="sv-backups">copias de seguridad</h2>
        </div>
        <form className="inline-form" onSubmit={(e) => { e.preventDefault(); backupNow(); }}>
          <Field label="Nombre de la copia (opcional)" htmlFor="bk-label" hint="Por ejemplo: antes de la misión del puerto.">
            <input id="bk-label" name="label" className="input" value={label} maxLength={40} autoComplete="off" onChange={(e) => setLabel(e.target.value)} />
          </Field>
          <Button kind="primary" type="submit" busy={busy === "backup"}>hacer copia ahora</Button>
        </form>
        {backups.loading && !backups.data ? <Skeleton rows={3} /> : null}
        {backups.data && backups.data.length === 0 ? (
          <p className="muted">Aún no hay copias. Ocaso hace una antes de cada partida si lo tienes activado en jugar.</p>
        ) : null}
        {backups.data && backups.data.length > 0 ? (
          <table className="table">
            <thead><tr><th scope="col">Copia</th><th scope="col">Hecha</th><th scope="col" className="num">Tamaño</th><th scope="col"><span className="visually-hidden">Acciones</span></th></tr></thead>
            <tbody>
              {backups.data.map((b) => (
                <tr key={b.file}>
                  <th scope="row"><span className="action__name">{b.label || (b.auto ? "antes de jugar" : "manual")}</span><span className="action__hint">{b.auto ? "automática, se guardan las últimas " + ov.config.keep_auto_backups : "manual, no se borra sola"}</span></th>
                  <td className="num">{b.created}</td>
                  <td className="num">{fmtMB(b.size)}</td>
                  <td className="cell-actions">
                    <Button kind="quiet" onClick={() => restore(b)} busy={busy === b.file} disabled={running}>restaurar</Button>
                    <Button kind="quiet" onClick={() => remove(b)}>borrar</Button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        ) : null}
      </section>
    </div>
  );
}
