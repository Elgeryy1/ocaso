import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { ask } from "../confirm";
import { Backup, CloudView, errText, fmtMB, ProfileKey, savesCloudApi } from "../api";
import { t } from "../i18n";
import { Button, Field, Notice, Segmented, Skeleton, useLoad } from "../ui";

// Copies of the saves in a cloud folder (OneDrive, Dropbox, Google Drive or any other): every
// backup Ocaso makes also goes to <folder>\Ocaso\partidas-<perfil>, and the cloud program uploads
// it. Only the newest N stay there. Restoring from there checks the zip and zips the current saves
// first, like any other restore.

export default function SavesCloud() {
  const [profile, setProfile] = useState<ProfileKey>("main");
  const view = useLoad<CloudView>(() => savesCloudApi.state(profile), [profile]);
  const [folder, setFolder] = useState("");
  const [keep, setKeep] = useState(10);
  const [busy, setBusy] = useState<string | null>(null);
  const [msg, setMsg] = useState<{ tone: "ok" | "error"; text: string } | null>(null);
  const v = view.data;

  useEffect(() => {
    if (!v) return;
    setFolder(v.folder || v.suggestions[0]?.path || "");
    setKeep(v.keep);
  }, [v?.folder, v?.keep, v?.suggestions.length]);

  async function run(id: string, fn: () => Promise<string | void>) {
    setBusy(id);
    setMsg(null);
    try {
      const ok = await fn();
      if (ok) setMsg({ tone: "ok", text: ok });
    } catch (e) {
      setMsg({ tone: "error", text: t(errText(e)) });
    } finally {
      setBusy(null);
    }
  }

  async function pick() {
    const dir = await open({ directory: true, multiple: false, title: t("Carpeta de la nube para las copias"), defaultPath: folder || undefined });
    if (typeof dir === "string") setFolder(dir);
  }

  const save = () => run("save", async () => {
    const n = await savesCloudApi.set(profile, folder, keep);
    view.setData(n);
    return t("Listo: cada copia de tus partidas irá también a {dir}.", { dir: n.target });
  });

  const turnOff = () => run("off", async () => {
    view.setData(await savesCloudApi.set(profile, "", keep));
    return t("Copia en la nube apagada. Las copias que ya había allí siguen en su sitio.");
  });

  const copyNow = () => run("copy", async () => {
    const name = await savesCloudApi.copyNow(profile);
    view.reload();
    return t("Copiada a la nube: {name}.", { name });
  });

  async function restore(b: Backup) {
    const yes = await ask(
      t("Tus partidas actuales de este perfil se guardan antes en una copia, por si quieres volver. Si la nube aún está bajando el archivo, espera a que termine."),
      { title: t("¿Restaurar {when} desde la nube?", { when: b.created }), kind: "warning", okLabel: t("restaurar") },
    );
    if (!yes) return;
    await run(b.file, async () => {
      const before = await savesCloudApi.restore(profile, b.file);
      view.reload();
      return t("Restaurado desde la nube. Tus partidas anteriores están en {where}.", { where: before ? t(before) : t("la copia previa") });
    });
  }

  const on = !!v?.folder;
  const keepId = "nube-keep";

  return (
    <section className="group" aria-labelledby="nube-title">
      <div className="group__head">
        <h2 id="nube-title">{t("copia en la nube")}</h2>
        <Segmented name={t("perfil de la nube")} value={profile} onChange={(p) => setProfile(p as ProfileKey)}
          options={[{ value: "main", label: t("historia") }, { value: "sandbox", label: t("sandbox") }]} />
      </div>
      <p className="muted">{t("Cada copia de tus partidas (la de antes de jugar y las que hagas a mano) se copia también a una carpeta de OneDrive, Dropbox o Google Drive, y su programa la sube a internet. Así no las pierdes si se rompe el disco.")}</p>
      {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}
      {view.error ? <Notice tone="error">{t(view.error)}</Notice> : null}
      {view.loading && !v ? <Skeleton rows={3} /> : null}

      {v ? (
        <>
          {on && !v.folder_ok ? <Notice tone="warn">{t("No encuentro la carpeta {dir}: ¿se ha desconectado el disco o has cerrado sesión en la nube? Las copias se siguen haciendo en tu PC.", { dir: v.folder })}</Notice> : null}
          {on && v.last_error ? <Notice tone="warn">{t("La última copia no llegó a la nube: {why}", { why: t(v.last_error) })}</Notice> : null}
          {on && v.folder_ok && !v.last_error ? (
            <Notice tone="ok">
              {v.last_copy
                ? t("Activada. Última copia en la nube: {name} ({when}).", { name: v.last_copy, when: v.last_copy_at })
                : t("Activada. La próxima copia irá también a {dir}.", { dir: v.target })}
            </Notice>
          ) : null}

          <form className="stack" onSubmit={(e) => { e.preventDefault(); save(); }}>
            <Field label={t("Carpeta de la nube")} htmlFor="nube-folder"
              hint={v.suggestions.length ? t("Encontradas en este PC: pulsa una para usarla.") : t("No he encontrado OneDrive, Dropbox ni Google Drive: elige la carpeta a mano.")}>
              <div className="row">
                <input id="nube-folder" className="input" value={folder} autoComplete="off" spellCheck={false} onChange={(e) => setFolder(e.target.value)} style={{ flex: "1 1 20rem", minWidth: 0 }} />
                <Button kind="quiet" onClick={pick}>{t("elegir…")}</Button>
              </div>
            </Field>
            {v.suggestions.length ? (
              <div className="row" role="group" aria-label={t("carpetas encontradas")}>
                {v.suggestions.map((s) => (
                  <Button key={s.path} kind="quiet" onClick={() => setFolder(s.path)} title={s.path}>{s.name}</Button>
                ))}
              </div>
            ) : null}
            <Field label={t("Copias que se guardan en la nube")} htmlFor={keepId} hint={t("Por perfil. Las más antiguas que puso Ocaso se borran de esa carpeta; lo demás que haya allí no se toca.")}>
              <input id={keepId} className="input" type="number" min={1} max={100} value={keep} onChange={(e) => setKeep(Math.max(1, Math.min(100, Number(e.target.value) || 1)))} style={{ maxWidth: "8rem" }} />
            </Field>
            <div className="row">
              <Button kind="primary" type="submit" busy={busy === "save"} disabled={busy !== null || !folder.trim()}>{on ? t("guardar") : t("activar")}</Button>
              {on ? <Button onClick={copyNow} busy={busy === "copy"} disabled={busy !== null || !v.folder_ok}>{t("copiar ahora")}</Button> : null}
              {on ? <Button kind="quiet" onClick={turnOff} busy={busy === "off"} disabled={busy !== null}>{t("desactivar")}</Button> : null}
            </div>
          </form>

          {on ? (
            <>
              <h3>{t("copias en la nube")}</h3>
              {v.copies.length === 0 ? (
                <p className="muted">{v.folder_ok ? t("Aún no hay copias de este perfil en la nube.") : t("Cuando vuelva la carpeta verás aquí sus copias.")}</p>
              ) : (
                <table className="table">
                  <thead><tr><th scope="col">{t("Copia")}</th><th scope="col">{t("Hecha")}</th><th scope="col" className="num">{t("Tamaño")}</th><th scope="col"><span className="visually-hidden">{t("Acciones")}</span></th></tr></thead>
                  <tbody>
                    {v.copies.map((b) => (
                      <tr key={b.file}>
                        <th scope="row"><span className="action__name">{b.label ? t(b.label) : (b.auto ? t("antes de jugar") : t("manual"))}</span><span className="action__hint">{b.name}</span></th>
                        <td className="num">{b.created}</td>
                        <td className="num">{fmtMB(b.size)}</td>
                        <td className="cell-actions">
                          <Button kind="quiet" onClick={() => restore(b)} busy={busy === b.file} disabled={busy !== null}>{t("restaurar")}</Button>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              )}
            </>
          ) : null}
        </>
      ) : null}
    </section>
  );
}
