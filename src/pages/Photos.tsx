import { useEffect, useMemo, useRef, useState } from "react";
import { ask } from "../confirm";
import { errText, fmtMB, Photo, PhotoGallery, photosApi, PROFILE_LABEL } from "../api";
import { t } from "../i18n";
import { Button, Notice, PageHead, Readout, Segmented, Select, Skeleton, useLoad } from "../ui";

// The Photo Mode gallery: VODKA 0.7.7 and later save each capture as a PNG in
// <data>\screenshots (one folder per port and profile). Small copies are made by Ocaso and kept
// in its own cache; the originals are never changed. Removing one sends it to the Recycle Bin.

const PAGE = 48;
/** Small copies made at the same time: enough to fill the grid quickly without blocking the PC. */
const AT_ONCE = 3;

/** Loads small copies for the photos shown, a few at a time, and keeps them while the page is open. */
function useThumbs(paths: string[]) {
  const [thumbs, setThumbs] = useState<Record<string, string>>({});
  const [failed, setFailed] = useState<Record<string, true>>({});
  const asked = useRef(new Set<string>());
  const done = useRef(new Set<string>());
  const key = paths.join("|");
  useEffect(() => {
    let live = true;
    const todo = paths.filter((p) => !asked.current.has(p));
    todo.forEach((p) => asked.current.add(p));
    let next = 0;
    async function worker() {
      while (live && next < todo.length) {
        const p = todo[next++];
        try {
          const url = await photosApi.thumb(p);
          done.current.add(p);
          if (live) setThumbs((m) => ({ ...m, [p]: url }));
        } catch {
          done.current.add(p);
          if (live) setFailed((m) => ({ ...m, [p]: true }));
        }
      }
    }
    Array.from({ length: AT_ONCE }).forEach(() => { void worker(); });
    return () => {
      live = false;
      // whatever was not loaded yet is asked again next time
      todo.forEach((p) => { if (!done.current.has(p)) asked.current.delete(p); });
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);
  return { thumbs, failed };
}

function profileName(p: string) {
  return PROFILE_LABEL[p] ?? p;
}

export default function Photos() {
  const [port, setPort] = useState("all");
  const [profile, setProfile] = useState("all");
  const [shown, setShown] = useState(PAGE);
  const [open, setOpen] = useState<Photo | null>(null);
  const [big, setBig] = useState<string | null>(null);
  const [bigError, setBigError] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [msg, setMsg] = useState<{ tone: "ok" | "error"; text: string } | null>(null);
  const gallery = useLoad<PhotoGallery>(() => photosApi.list(), []);
  const viewer = useRef<HTMLElement>(null);

  const places = gallery.data?.places ?? [];
  const ports = useMemo(() => {
    const seen = new Map<string, string>();
    places.forEach((p) => seen.set(p.port_id, p.port_name));
    return [...seen.entries()];
  }, [places]);
  const profiles = useMemo(() => [...new Set(places.filter((p) => port === "all" || p.port_id === port).map((p) => p.profile))], [places, port]);
  const photos = useMemo(
    () => (gallery.data?.photos ?? []).filter((f) => (port === "all" || f.port_id === port) && (profile === "all" || f.profile === profile)),
    [gallery.data, port, profile],
  );
  const visible = photos.slice(0, shown);
  const { thumbs, failed } = useThumbs(visible.map((f) => f.path));

  useEffect(() => { setShown(PAGE); }, [port, profile]);
  useEffect(() => { if (profile !== "all" && !profiles.includes(profile as never)) setProfile("all"); }, [profiles, profile]);

  useEffect(() => {
    setBig(null);
    setBigError(null);
    if (!open) return;
    let live = true;
    photosApi.thumb(open.path, true)
      .then((u) => { if (live) setBig(u); })
      .catch((e) => { if (live) setBigError(t(errText(e))); });
    viewer.current?.focus();
    return () => { live = false; };
  }, [open]);

  async function run(id: string, fn: () => Promise<unknown>, ok?: string) {
    setBusy(id);
    setMsg(null);
    try {
      await fn();
      if (ok) setMsg({ tone: "ok", text: ok });
    } catch (e) {
      setMsg({ tone: "error", text: t(errText(e)) });
    } finally {
      setBusy(null);
    }
  }

  async function trash(f: Photo) {
    const yes = await ask(
      t("{name} irá a la papelera de reciclaje de Windows. Podrás recuperarla desde allí mientras no la vacíes.", { name: f.name }),
      { title: t("¿Mandar la foto a la papelera?"), kind: "warning", okLabel: t("mandar a la papelera") },
    );
    if (!yes) return;
    await run("trash", async () => {
      await photosApi.trash(f.path);
      setOpen(null);
      gallery.setData((g) => (g ? { ...g, photos: g.photos.filter((x) => x.path !== f.path) } : g));
    }, t("Foto enviada a la papelera de reciclaje."));
  }

  const total = places.reduce((n, p) => n + p.bytes, 0);
  const portOptions = ["all", ...ports.map(([id]) => id)];
  const portLabel = (v: string) => (v === "all" ? t("todos los ports") : ports.find(([id]) => id === v)?.[1] ?? v);

  return (
    <div className="page">
      <PageHead
        title={t("fotos")}
        line={t("Las fotos del modo foto de VODKA (0.7.7 o posterior), de todos tus ports y perfiles. Ocaso hace copias pequeñas para verlas aquí y nunca cambia las originales.")}
        actions={<Button kind="quiet" onClick={() => gallery.reload()} busy={gallery.loading && !!gallery.data}>{t("actualizar")}</Button>}
      />
      {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}
      {gallery.error ? <Notice tone="error">{t(gallery.error)}</Notice> : null}
      {gallery.loading && !gallery.data ? <Skeleton rows={6} /> : null}

      {gallery.data && places.length === 0 ? (
        <div className="empty">
          <h2>{t("sin ports con modo foto")}</h2>
          <p>{t("Añade un port en «ports». Las fotos se guardan en la carpeta screenshots de los datos de cada perfil.")}</p>
        </div>
      ) : null}

      {gallery.data && places.length > 0 ? (
        <>
          <section className="group" aria-labelledby="ph-filter">
            <div className="group__head">
              <h2 id="ph-filter">{t("{n} fotos", { n: photos.length })}</h2>
              <span className="muted">{t("{size} en total", { size: fmtMB(total) })}</span>
            </div>
            <div className="row">
              {ports.length > 1 ? (
                <Select id="ph-port" value={port} options={portOptions} onChange={setPort} labels={portLabel} />
              ) : null}
              {profiles.length > 1 ? (
                <Segmented name={t("perfil")} value={profile} onChange={setProfile}
                  options={[{ value: "all", label: t("todos") }, ...profiles.map((p) => ({ value: p, label: profileName(p) }))]} />
              ) : null}
            </div>
            <details className="disclosure">
              <summary>{t("carpetas de capturas")}</summary>
              <table className="table">
                <thead><tr><th scope="col">{t("Port")}</th><th scope="col">{t("Perfil")}</th><th scope="col" className="num">{t("Fotos")}</th><th scope="col" className="num">{t("Tamaño")}</th><th scope="col"><span className="visually-hidden">{t("Acciones")}</span></th></tr></thead>
                <tbody>
                  {places.map((p) => (
                    <tr key={p.dir}>
                      <th scope="row"><span className="action__name">{p.port_name}</span><span className="action__hint">{p.dir}</span></th>
                      <td>{profileName(p.profile)}</td>
                      <td className="num">{p.count}</td>
                      <td className="num">{fmtMB(p.bytes)}</td>
                      <td className="cell-actions">
                        <Button kind="quiet" onClick={() => run("dir" + p.dir, () => photosApi.openFolder({ dir: p.dir }))} busy={busy === "dir" + p.dir}>{t("abrir carpeta")}</Button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </details>
          </section>

          {open ? (
            <section className="group" aria-labelledby="ph-open" ref={viewer} tabIndex={-1}>
              <div className="group__head">
                <h2 id="ph-open">{open.taken || open.name}</h2>
                <Button kind="quiet" onClick={() => setOpen(null)}>{t("cerrar")}</Button>
              </div>
              {big ? <img className="shop-pic shop-pic--big" src={big} alt={t("Foto del {date} en {port}", { date: open.taken || open.name, port: open.port_name })} style={{ aspectRatio: open.width && open.height ? `${open.width} / ${open.height}` : undefined, objectFit: "contain" }} /> : null}
              {!big && !bigError ? <div className="shop-pic shop-pic--empty shop-pic--big" aria-hidden="true" /> : null}
              {bigError ? <Notice tone="warn">{bigError}</Notice> : null}
              <dl className="readouts">
                <Readout label={t("Port")} value={`${open.port_name} · ${profileName(open.profile)}`} />
                <Readout label={t("Tamaño")} value={open.width ? `${open.width} × ${open.height} · ${fmtMB(open.size)}` : fmtMB(open.size)} />
                <Readout label={t("Archivo")} value={open.name} />
              </dl>
              <div className="row">
                <Button kind="primary" onClick={() => run("open", () => photosApi.open(open.path))} busy={busy === "open"} disabled={busy !== null}>{t("abrir")}</Button>
                <Button onClick={() => run("copy", () => photosApi.copy(open.path), t("Foto copiada: pégala donde quieras."))} busy={busy === "copy"} disabled={busy !== null}>{t("copiar")}</Button>
                <Button kind="quiet" onClick={() => run("show", () => photosApi.openFolder({ path: open.path }))} busy={busy === "show"} disabled={busy !== null}>{t("ver en la carpeta")}</Button>
                <Button kind="danger" onClick={() => trash(open)} busy={busy === "trash"} disabled={busy !== null}>{t("a la papelera")}</Button>
              </div>
            </section>
          ) : null}

          {photos.length === 0 ? (
            <div className="empty empty--inline">
              <h3>{t("aún no hay fotos")}</h3>
              <p>{t("Haz fotos con el modo foto de VODKA (0.7.7 o posterior) y aparecerán aquí. LarpCity no tiene modo foto.")}</p>
            </div>
          ) : (
            <ul className="shop-grid" aria-label={t("fotos")} style={{ listStyle: "none", padding: 0, margin: 0 }}>
              {visible.map((f) => (
                <li key={f.path}>
                  <button type="button" className="shop-card" onClick={() => setOpen(f)} aria-pressed={open?.path === f.path}>
                    {thumbs[f.path]
                      ? <img className="shop-pic" src={thumbs[f.path]} alt="" loading="lazy" />
                      : <span className={"shop-pic shop-pic--empty"} aria-hidden="true" />}
                    <span className="shop-card__body">
                      <span className="shop-card__title">{f.taken || f.name}</span>
                      <span className="shop-card__meta">
                        {f.port_name} · {profileName(f.profile)} · {fmtMB(f.size)}
                        {failed[f.path] ? " · " + t("sin vista previa") : ""}
                      </span>
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          )}
          {photos.length > shown ? (
            <div className="row">
              <Button onClick={() => setShown((n) => n + PAGE)}>{t("ver {n} más", { n: Math.min(PAGE, photos.length - shown) })}</Button>
            </div>
          ) : null}
        </>
      ) : null}
    </div>
  );
}
