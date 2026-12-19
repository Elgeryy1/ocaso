import { useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { ask } from "../confirm";
import { api, PROFILE_LABEL, Backup, errText, fmtMB, Overview, ProfileKey, Slot } from "../api";
import { t } from "../i18n";
import { Button, Field, Notice, PageHead, Segmented, Skeleton, useLoad } from "../ui";
import { SettingsCarry } from "./SettingsCarry";
import { TransferBackups } from "./Transfer";
import SavesCloud from "./SavesCloud";

const KIND: Record<string, string> = { partida: t("partida"), perfil: t("perfil del jugador"), ajustes: t("ajustes del juego"), otro: t("otro") };

// Two tabs of partidas: «mis partidas» (the slots of each profile) and «copias» (Ocaso's backups,
// the ones from bringing saves, and the F10 settings of another port).
export function Saves({ ov, refresh, part = "mis" }: { ov: Overview; refresh: () => void; part?: "mis" | "copias" }) {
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
      setMsg(b ? { tone: "ok", text: t("Copia creada: {name}.", { name: b.name }) } : { tone: "error", text: t("No hay partidas que copiar en este perfil.") });
      setLabel("");
      backups.reload();
    } catch (e) {
      setMsg({ tone: "error", text: t(errText(e)) });
    } finally {
      setBusy(null);
    }
  }

  async function restore(b: Backup) {
    const ok = await ask(
      t("Las partidas actuales de {who} se guardan antes en una copia «antes de restaurar» y después se sustituyen por las de {date}.", { who: t(PROFILE_LABEL[profile]), date: b.created }),
      { title: t("Restaurar partidas"), kind: "warning", okLabel: t("restaurar"), cancelLabel: t("cancelar") },
    );
    if (!ok) return;
    setBusy(b.file);
    try {
      const before = await api.restoreBackup(profile, b.file);
      setMsg({ tone: "ok", text: t("Restaurado. Tus partidas anteriores están en {where}.", { where: before ? t(before) : t("la copia previa") }) });
      slots.reload();
      backups.reload();
    } catch (e) {
      setMsg({ tone: "error", text: t(errText(e)) });
    } finally {
      setBusy(null);
    }
  }

  async function remove(b: Backup) {
    const ok = await ask(t("Se borra para siempre la copia {name}. Tus partidas actuales no cambian.", { name: b.name }), { title: t("Borrar copia"), kind: "warning", okLabel: t("borrar"), cancelLabel: t("cancelar") });
    if (!ok) return;
    try { await api.deleteBackup(profile, b.file); backups.reload(); } catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); }
  }

  async function importZip() {
    setMsg(null);
    const file = await open({ multiple: false, directory: false, title: t("Zip con partidas del juego"), filters: [{ name: "Zip", extensions: ["zip"] }] });
    if (!file || Array.isArray(file)) return;
    setBusy("import");
    try {
      const info = await api.inspectImport(file);
      const who = PROFILE_LABEL[profile];
      const list = info.partidas.length ? info.partidas.slice(0, 8).join(", ") + (info.partidas.length > 8 ? " " + t("y {n} más", { n: info.partidas.length - 8 }) : "") : t("ninguna partida de historia");
      const ok = await ask(
        t("El zip trae {n} {saves} ({list}){profile}, {size} en {files} archivos.", { n: info.partidas.length, saves: info.partidas.length === 1 ? t("partida") : t("partidas"), list, profile: info.has_profile ? " " + t("y un perfil de jugador") : "", size: fmtMB(info.size), files: info.files }) + "\n\n" + t("Se añaden a {who}: solo se sustituyen las ranuras con el mismo número; tu perfil, tus ajustes y el resto de partidas se quedan. Antes se guarda todo en una copia «antes de importar», que puedes restaurar aquí mismo.", { who }),
        { title: t("Importar partidas en {who}", { who }), kind: "warning", okLabel: t("importar"), cancelLabel: t("cancelar") },
      );
      if (!ok) return;
      const before = await api.importSaves(profile, file);
      setMsg({ tone: "ok", text: t("Importadas en {who}.", { who }) + (before ? " " + t("Tus partidas anteriores están en la copia {name}.", { name: before }) : "") });
      slots.reload();
      backups.reload();
      refresh();
    } catch (e) {
      setMsg({ tone: "error", text: t(errText(e)) });
    } finally {
      setBusy(null);
    }
  }

  async function copyToSandbox() {
    const ok = await ask(t("El sandbox recibe una copia de tus partidas de historia. Si ya tenía partidas, antes se guardan en una copia."), { title: t("Copiar a sandbox"), okLabel: t("copiar"), cancelLabel: t("cancelar") });
    if (!ok) return;
    setBusy("copy");
    try { const r = await api.initSandbox(true); setMsg({ tone: "ok", text: t("Sandbox actualizado: {r}.", { r: r ? t(r) : t("listo") }) }); refresh(); } catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); } finally { setBusy(null); }
  }

  return (
    <div className="page">
      <PageHead
        title={part === "copias" ? t("copias") : t("mis partidas")}
        line={t("Las ranuras se leen de la cabecera de cada guardado. Las copias van a Larp\\enhanced\\backups y nunca tocan la caché.")}
        actions={
          <Segmented name="perfil" value={profile} onChange={(v) => setProfile(v as ProfileKey)}
            options={[{ value: "main", label: t("historia") }, { value: "sandbox", label: t("sandbox") }]} />
        }
      />
      {running ? <Notice tone="warn">{t("El juego está abierto: puedes hacer copias, pero restaurar espera a que lo cierres.")}</Notice> : null}
      {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}

      {part === "mis" ? <section className="group" aria-labelledby="sv-slots">
        <h2 id="sv-slots">{t("ranuras")}</h2>
        {slots.error ? <Notice tone="error">{t(slots.error)}</Notice> : null}
        {slots.loading && !slots.data ? <Skeleton rows={5} /> : null}
        {slots.data && slots.data.length === 0 ? (
          <div className="empty empty--inline">
            <h3>{t("sin partidas en este perfil")}</h3>
            <p>{profile === "sandbox" ? (ov.sandbox_ready ? t("Juega en sandbox para crear una, o copia aquí las de historia.") : t("Prepara el sandbox desde inicio.")) : t("Guarda una partida en el juego y aparecerá aquí.")}</p>
            {profile === "sandbox" && ov.sandbox_ready ? <Button onClick={copyToSandbox} busy={busy === "copy"} disabled={running || busy !== null}>{t("copiar partidas de historia")}</Button> : null}
          </div>
        ) : null}
        {slots.data && slots.data.length > 0 ? (
          <table className="table">
            <thead><tr><th scope="col">{t("Nombre")}</th><th scope="col">{t("Tipo")}</th><th scope="col">{t("Guardado")}</th><th scope="col" className="num">{t("Tamaño")}</th></tr></thead>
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
          <Button onClick={importZip} busy={busy === "import"} disabled={running || busy !== null || (profile === "sandbox" && !ov.sandbox_ready)}>{t("importar .zip")}</Button>
          <Button kind="quiet" onClick={() => api.openFolder(`saves-${profile}`).catch((e) => setMsg({ tone: "error", text: t(errText(e)) }))}>{t("abrir carpeta")}</Button>
          {profile === "sandbox" && ov.sandbox_ready && slots.data?.length ? (
            <Button kind="quiet" onClick={copyToSandbox} busy={busy === "copy"} disabled={running || busy !== null}>{t("volver a copiar las de historia")}</Button>
          ) : null}
        </div>
      </section> : null}

      {part === "copias" ? <section className="group" aria-labelledby="sv-backups">
        <div className="group__head">
          <h2 id="sv-backups">{t("copias de seguridad")}</h2>
        </div>
        <form className="inline-form" onSubmit={(e) => { e.preventDefault(); backupNow(); }}>
          <Field label={t("Nombre de la copia (opcional)")} htmlFor="bk-label" hint={t("Por ejemplo: antes de la misión del puerto.")}>
            <input id="bk-label" name="label" className="input" value={label} maxLength={40} autoComplete="off" onChange={(e) => setLabel(e.target.value)} />
          </Field>
          <Button kind="primary" type="submit" busy={busy === "backup"} disabled={busy !== null}>{t("hacer copia ahora")}</Button>
        </form>
        {backups.loading && !backups.data ? <Skeleton rows={3} /> : null}
        {backups.data && backups.data.length === 0 ? (
          <p className="muted">{t("Aún no hay copias. Ocaso hace una antes de cada partida si lo tienes activado en ajustes.")}</p>
        ) : null}
        {backups.data && backups.data.length > 0 ? (
          <table className="table">
            <thead><tr><th scope="col">{t("Copia")}</th><th scope="col">{t("Hecha")}</th><th scope="col" className="num">{t("Tamaño")}</th><th scope="col"><span className="visually-hidden">{t("Acciones")}</span></th></tr></thead>
            <tbody>
              {backups.data.map((b) => (
                <tr key={b.file}>
                  <th scope="row"><span className="action__name">{b.label ? t(b.label) : (b.auto ? t("antes de jugar") : t("manual"))}</span><span className="action__hint">{b.auto ? t("automática, se guardan las últimas {n}", { n: ov.config.keep_auto_backups }) : t("manual, no se borra sola")}</span></th>
                  <td className="num">{b.created}</td>
                  <td className="num">{fmtMB(b.size)}</td>
                  <td className="cell-actions">
                    <Button kind="quiet" onClick={() => restore(b)} busy={busy === b.file} disabled={running || busy !== null}>{t("restaurar")}</Button>
                    <Button kind="quiet" onClick={() => remove(b)} disabled={busy !== null}>{t("borrar")}</Button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        ) : null}
      </section> : null}

      {part === "copias" ? <>
        <SavesCloud />
        <TransferBackups running={running} />
        <SettingsCarry running={running} />
      </> : null}
    </div>
  );
}
