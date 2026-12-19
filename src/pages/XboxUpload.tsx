import { useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";
import { ask } from "../confirm";
import { api, CloudSlot, errText, FoundSave, SavePlace, XboxCloud, XboxCode, XboxSaveCheck, XboxStatus } from "../api";
import { LOCALE, t } from "../i18n";
import { Button, Notice, Select, Skeleton } from "../ui";

// Beta: a story save from this PC goes up to its own slot in the account's Xbox cloud (xbox.rs
// `upload`). Laid out as a bridge: what is on this PC on the left, what the Xbox has on the right,
// the slot that gets replaced marked on both. Ocaso only replaces a slot the cloud already has,
// takes a verified copy of it first (with the cloud locked) and can put it back («deshacer»).
// It works on its own: it signs in to Xbox itself and finds the saves itself; every prop is optional.

type Msg = { tone: "ok" | "error" | "warn" | "info"; text: string } | null;
type Props = { places?: SavePlace[]; gamertag?: string; startPlace?: string; running?: boolean; stage?: string | null };
type Progress = { done: number; total: number; what: string };

const when = (s: number) => (s ? new Date(s * 1000).toLocaleString(LOCALE, { dateStyle: "medium", timeStyle: "short" }) : "");
const slotWhen = (s: CloudSlot) => (s.saved ? when(s.saved) : s.client_file_time ? new Date(s.client_file_time).toLocaleString(LOCALE, { dateStyle: "medium", timeStyle: "short" }) : "");
const titleOf = (s: FoundSave) => s.title || t(s.label);
const mb = (n: number) => (n / 1048576).toFixed(n < 10485760 ? 1 : 0);

export function XboxUpload({ places: given, startPlace }: Props = {}) {
  const [places, setPlaces] = useState<SavePlace[]>(given ?? []);
  const [source, setSource] = useState("");
  const [saves, setSaves] = useState<FoundSave[] | null>(null);
  const [warnings, setWarnings] = useState<string[]>([]);
  const [save, setSave] = useState("");
  const [check, setCheck] = useState<XboxSaveCheck | null>(null);
  const [xb, setXb] = useState<XboxStatus | null>(null);
  const [code, setCode] = useState<XboxCode | null>(null);
  const [cloud, setCloud] = useState<XboxCloud | null>(null);
  const [cloudErr, setCloudErr] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [progress, setProgress] = useState<Progress | null>(null);
  const [msg, setMsg] = useState<Msg>(null);
  const msgRef = useRef<HTMLDivElement>(null);

  const withSaves = places.filter((p) => p.stories > 0);
  const placeLabel = (id: string) => places.find((p) => p.id === id)?.label ?? id;
  const sourceLabel = (s: string) => (s.startsWith("place:") ? placeLabel(s.slice(6)) : s.split(/[\\/]/).filter(Boolean).pop() ?? s);

  const loadCloud = () => {
    setBusy((b) => b ?? "cloud");
    setCloudErr(null);
    return api.xboxCloudSlots()
      .then((c) => setCloud(c))
      .catch((e) => setCloudErr(t(errText(e))))
      .finally(() => setBusy((b) => (b === "cloud" ? null : b)));
  };

  useEffect(() => {
    if (!given) api.transferState().then((s) => setPlaces(s.places)).catch(() => undefined);
    api.xboxStatus().then(setXb).catch(() => setXb({ signed_in: false, gamertag: "" }));
    const un = listen<[number, number, string]>("xbox-progress", (e) => {
      const [done, total, what] = e.payload;
      setProgress({ done, total, what });
    }).catch(() => () => undefined);
    // The Microsoft sign-in finished (or failed) in its window.
    const un2 = listen<{ ok: boolean; gamertag?: string; error?: string }>("xbox-login", (e) => {
      setCode(null);
      if (e.payload.ok) setXb({ signed_in: true, gamertag: e.payload.gamertag ?? "" });
      else setMsg({ tone: "error", text: e.payload.error ? t(e.payload.error) : t("No se pudo iniciar sesión.") });
    }).catch(() => () => undefined);
    return () => { un.then((f) => f()); un2.then((f) => f()); };
  }, []);

  useEffect(() => { if (given) setPlaces(given); }, [given]);

  // The first source: the place the caller suggests, else the first with story saves.
  useEffect(() => {
    if (source || !withSaves.length) return;
    const first = withSaves.find((p) => p.id === startPlace) ?? withSaves[0];
    setSource(`place:${first.id}`);
  }, [places]);

  useEffect(() => {
    if (!source) return;
    let live = true;
    setSaves(null);
    setSave("");
    setCheck(null);
    api.transferScan(source).then((s) => {
      if (!live) return;
      const list = s.saves.filter((c) => c.story || c.name.startsWith("sin-nombre"));
      setSaves(list);
      setWarnings(s.warnings);
      const newest = list.filter((c) => c.ok).sort((a, b) => b.saved - a.saved)[0];
      setSave(newest?.id ?? "");
    }).catch((e) => { if (live) { setSaves([]); setMsg({ tone: "error", text: t(errText(e)) }); } });
    return () => { live = false; };
  }, [source]);

  useEffect(() => {
    if (!save || !source) { setCheck(null); return; }
    let live = true;
    api.xboxUploadCheck(source, save).then((c) => { if (live) setCheck(c); }).catch((e) => { if (live) setCheck({ slot: "", label: "", title: "", saved: 0, problems: [errText(e)] }); });
    return () => { live = false; };
  }, [source, save]);

  useEffect(() => { if (xb?.signed_in) loadCloud(); else setCloud(null); }, [xb?.signed_in]);
  useEffect(() => { if (msg) msgRef.current?.scrollIntoView({ behavior: window.matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth", block: "nearest" }); }, [msg]);

  const run = async (key: string, f: () => Promise<unknown>) => {
    setBusy(key);
    setMsg(null);
    setProgress(null);
    try { await f(); } catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); } finally { setBusy(null); setProgress(null); }
  };

  const pickFolder = async () => {
    const dir = await open({ directory: true, title: t("Carpeta con tu partida") });
    if (typeof dir === "string") setSource(dir);
  };
  const pickZip = async () => {
    const f = await open({ multiple: false, directory: false, title: t("Zip con tu partida"), filters: [{ name: "Zip", extensions: ["zip"] }] });
    if (typeof f === "string") setSource(f);
  };
  const login = () => run("login", async () => {
    setCode(await api.xboxLogin());
    await api.inappSite("microsoft");
  });
  const logout = () => api.xboxLogout().then(() => { setXb({ signed_in: false, gamertag: "" }); setCloud(null); }).catch((e) => setMsg({ tone: "error", text: t(errText(e)) }));

  const chosen = saves?.find((s) => s.id === save) ?? null;
  const target = check && cloud ? cloud.slots.find((s) => s.name === check.slot) ?? null : null;
  const gamertag = cloud?.gamertag || xb?.gamertag || "";
  const ready = !!chosen && !!check && check.problems.length === 0 && !!target && !!cloud?.beta;
  const pcNewer = !!(chosen && target && chosen.saved && target.saved && chosen.saved > target.saved);
  const cloudNewer = !!(chosen && target && chosen.saved && target.saved && target.saved > chosen.saved);
  const working = busy === "up" || busy === "undo";

  const upload = async () => {
    if (!ready || !chosen || !check || !target) return;
    const from = `«${titleOf(chosen)}»${chosen.saved ? ` (${when(chosen.saved)})` : ""}`;
    const replaced = `${t(target.label)}: «${target.title || t("sin título")}»${slotWhen(target) ? ` (${slotWhen(target)})` : ""}`;
    const ok = await ask(
      t("En la nube de {gamertag} se sustituye\n{replaced}\npor {from}, de {origin}.", { gamertag, replaced, from, origin: sourceLabel(source) })
        + (cloudNewer ? `\n\n${t("Ojo: la partida de la nube es más nueva que la que vas a subir.")}` : "")
        + `\n\n${t("Antes de cambiar nada, Ocaso guarda en este PC una copia de esa ranura y luego puedes deshacerlo.")}`
        + `\n\n${t("¿Has guardado y salido del juego del todo en la Xbox, sin dejarlo en Quick Resume?")}`,
      { title: t("Subir a la nube de Xbox (beta)"), kind: "warning", okLabel: t("subir"), cancelLabel: t("cancelar") },
    );
    if (!ok) return;
    await run("up", async () => {
      setMsg({ tone: "ok", text: t(await api.xboxUpload(source, chosen.id, check.slot)) });
      await loadCloud();
    });
  };

  const undo = async () => {
    const u = cloud?.undo;
    if (!u) return;
    const ok = await ask(
      t("{label} de la nube de {gamertag} vuelve a tener «{back}»{date}, la partida que había antes de la última subida. Solo se hace si en la Xbox no has guardado en esa ranura desde entonces.", { label: t(u.label), gamertag, back: u.back_title || t("sin título"), date: u.back_saved ? ` (${when(u.back_saved)})` : "" })
        + `\n\n${t("¿Has salido del juego del todo en la Xbox?")}`,
      { title: t("Deshacer la última subida"), kind: "warning", okLabel: t("deshacer"), cancelLabel: t("cancelar") },
    );
    if (!ok) return;
    await run("undo", async () => {
      setMsg({ tone: "ok", text: t(await api.xboxUndo()) });
      await loadCloud();
    });
  };

  const releaseLock = () => run("lock", async () => {
    setMsg({ tone: "ok", text: t(await api.xboxReleaseLock()) });
    await loadCloud();
  });

  const progressText = progress ? (progress.total > 0 ? t("{what}: {done} de {total} MB", { what: t(progress.what), done: mb(progress.done), total: mb(progress.total) }) : t(progress.what)) : t("empezando");

  return (
    <section className="group stack" aria-labelledby="xup-h">
      <div className="group__head">
        <h2 id="xup-h">{t("subir a tu Xbox")} <span className="pill pill--sun">beta</span></h2>
      </div>
      <p className="group__line">{t("Lleva una partida de historia del PC a la nube de tu Xbox. Va a su misma ranura, solo si esa ranura ya existe en la nube, y antes Ocaso guarda una copia de lo que había. Pruébalo primero con un perfil secundario.")}</p>
      <div ref={msgRef}>{msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}</div>

      <div className="choice">
        {/* ---------- this PC ---------- */}
        <div className="stack" role="region" aria-labelledby="xup-pc-h">
          <h3 id="xup-pc-h">{t("en este PC")}</h3>
          <div className="stack">
            {withSaves.length || (source && !source.startsWith("place:")) ? (
              <Select id="xup-src" value={source} options={[...withSaves.map((p) => `place:${p.id}`), ...(source && !source.startsWith("place:") ? [source] : [])]} labels={sourceLabel} onChange={setSource} disabled={working} />
            ) : <p className="muted">{t("No hay partidas en tus ports: elige una carpeta o un zip.")}</p>}
            <div className="row">
              <Button kind="quiet" onClick={pickFolder} disabled={working}>{t("otra carpeta")}</Button>
              <Button kind="quiet" onClick={pickZip} disabled={working}>{t("un zip")}</Button>
            </div>
          </div>
          {source && saves === null ? <Skeleton rows={3} /> : saves && saves.length === 0 ? (
            <p className="muted">{t("No he encontrado partidas de historia ahí.")}{warnings.length ? ` ${warnings.map((w) => t(w)).join(". ")}.` : ""}</p>
          ) : saves ? (
            <div className="stack" role="radiogroup" aria-label={t("Partida que se sube")}>
              {saves.map((s) => {
                const on = s.id === save;
                const inside = on && check && check.slot && check.slot !== s.name ? check.label : "";
                return (
                  <button key={s.id} type="button" role="radio" aria-checked={on} className={"card" + (on ? " card--active" : "")} onClick={() => setSave(s.id)} disabled={!s.ok || working}>
                    <span className="card__title">{titleOf(s)}</span>
                    <span className="card__line">{t(s.label)}{s.saved ? `, ${when(s.saved)}` : ""}</span>
                    {!s.ok ? <span className="card__meta">{t("No se puede subir: {why}.", { why: s.problems.map((p) => t(p)).join("; ") })}</span> : null}
                    {inside ? <span className="card__meta">{t("Por dentro es «{slot}»: va a esa ranura.", { slot: t(inside) })}</span> : null}
                    {on && pcNewer ? <span className="pill pill--ok">{t("más nueva")}</span> : null}
                  </button>
                );
              })}
            </div>
          ) : null}
          {check && check.problems.length ? <Notice tone="warn">{t("Esta partida no se puede subir: {why}.", { why: check.problems.map((p) => t(p)).join("; ") })}</Notice> : null}
        </div>

        {/* ---------- the Xbox ---------- */}
        <div className="stack" role="region" aria-labelledby="xup-xb-h">
          <h3 id="xup-xb-h">{t("en tu Xbox")}</h3>
          {xb === null ? <Skeleton rows={2} /> : xb.signed_in ? (
            <div className="row">
              <span>{t("Cuenta")} <strong>{gamertag}</strong></span>
              <Button kind="quiet" onClick={loadCloud} busy={busy === "cloud"} disabled={busy !== null}>{t("actualizar")}</Button>
              <Button kind="quiet" onClick={logout} disabled={busy !== null}>{t("cerrar sesión")}</Button>
            </div>
          ) : code ? (
            <div className="stack">
              <p>{t("En la ventana de Microsoft escribe este código y entra con tu cuenta de Xbox. Ocaso no ve tu contraseña.")}</p>
              <span className="xcode" aria-label={t("Código para Microsoft")}>{code.user_code}</span>
              <div className="row">
                <Button onClick={() => api.inappSite("microsoft").catch((e) => setMsg({ tone: "error", text: t(errText(e)) }))}>{t("abrir otra vez la ventana")}</Button>
                <Button kind="quiet" onClick={() => { setCode(null); api.xboxLogout().catch(() => undefined); }}>{t("cancelar")}</Button>
              </div>
            </div>
          ) : (
            <div className="stack">
              <p className="muted">{t("Inicia sesión con la cuenta de Xbox a la que quieres subir la partida. Se abre la página de Microsoft dentro de Ocaso y solo te pide un código.")}</p>
              <div className="row"><Button kind="primary" onClick={login} busy={busy === "login"}>{t("iniciar sesión")}</Button></div>
            </div>
          )}

          {cloud?.lock_pending ? (
            <Notice tone="warn">
              {t("Una subida anterior no pudo soltar el bloqueo de tu nube; mientras siga, la Xbox puede decir que la nube está ocupada.")}{" "}
              <Button kind="quiet" onClick={releaseLock} busy={busy === "lock"} disabled={busy !== null}>{t("soltar el bloqueo")}</Button>
            </Notice>
          ) : null}
          {cloudErr ? <Notice tone="error">{cloudErr}</Notice> : null}
          {xb?.signed_in && !cloud && !cloudErr ? <Skeleton rows={3} /> : null}
          {cloud && cloud.slots.length === 0 ? <p className="muted">{t("La nube de {name} no tiene partidas de historia todavía: entra en el juego con esa cuenta en la Xbox, guarda una vez y vuelve.", { name: gamertag })}</p> : null}
          {cloud && cloud.slots.length ? (
            <div className="stack" role="list" aria-label={t("Ranuras de la nube")}>
              {cloud.slots.map((s) => {
                const hit = target?.name === s.name;
                return (
                  <div key={s.name} role="listitem" className={"card" + (hit ? " card--active card--sun" : "")} aria-current={hit ? "true" : undefined}>
                    <span className="card__title">{s.title || t(s.label)}</span>
                    <span className="card__line">{t(s.label)}{slotWhen(s) ? `, ${slotWhen(s)}` : ""}</span>
                    {hit ? (
                      <span className="row">
                        <span className="pill pill--sun">{t("se sustituye")}</span>
                        {cloudNewer ? <span className="pill pill--bad">{t("más nueva")}</span> : null}
                      </span>
                    ) : null}
                  </div>
                );
              })}
            </div>
          ) : null}
          {cloud && check && check.problems.length === 0 && !target ? (
            <Notice tone="warn">{t("En la nube no hay {slot}. Ocaso solo sustituye ranuras que ya existen: guarda una vez en esa ranura desde la Xbox y vuelve.", { slot: t(check.label) })}</Notice>
          ) : null}
        </div>
      </div>

      {/* ---------- what happens, and the button ---------- */}
      {cloud && !cloud.beta ? <Notice tone="info">{t("Subir a la Xbox está en pruebas: elige el canal beta en «ajustes» para usarlo.")}</Notice> : null}
      {chosen && target ? (
        <p className="lead" aria-live="polite">
          <strong>{titleOf(chosen)}</strong> → {t("{label} de {gamertag}", { label: t(target.label), gamertag })}{target.title ? <>, {t("en lugar de")} <strong>{target.title}</strong></> : null}
        </p>
      ) : null}
      <ol className="steps">
        <li><span>{t("En la Xbox,")} <strong>{t("guarda y sal del juego del todo")}</strong> {t("(botón Xbox, el juego, Menú, «Salir»). Si se queda en Quick Resume, la nube sigue bloqueada.")}</span></li>
        <li><span>{t("No abras el juego en la Xbox mientras Ocaso sube la partida.")}</span></li>
        <li><span>{t("Después abre el juego en la Xbox. Si dice que hay un conflicto entre partidas, elige")} <strong>{t("la de la nube")}</strong>.</span></li>
      </ol>
      <div className="row">
        <Button kind="primary" big onClick={upload} busy={busy === "up"} disabled={!ready || busy !== null}>
          {chosen && target ? t("subir a {label}", { label: t(target.label) }) : t("subir")}
        </Button>
        {working ? <Button kind="quiet" onClick={() => api.xboxCancel().catch(() => undefined)}>{t("cancelar")}</Button> : null}
      </div>
      {working ? (
        <div className="stack" role="status">
          <div className="progress" aria-hidden="true">
            <div className="progress__bar" style={{ transform: `scaleX(${progress && progress.total > 0 ? Math.min(1, progress.done / progress.total) : 0.04})` }} />
            <span className="progress__label">{progressText}</span>
          </div>
          <p className="muted">{progressText}. {t("«Cancelar» solo para antes de cambiar la ranura; después, la subida termina sola.")}</p>
        </div>
      ) : null}

      {cloud?.undo ? (
        <div className="stack" role="region" aria-labelledby="xup-undo-h">
          <h3 id="xup-undo-h">{t("si la subida no va bien")}</h3>
          <p className="group__line">
            {t("La última subida puso «{title}» en {label}. Deshacerla vuelve a dejar «{back}»{date}, siempre que en la Xbox no hayas guardado en esa ranura desde entonces.", { title: cloud.undo.title || t("sin título"), label: t(cloud.undo.label), back: cloud.undo.back_title || t("sin título"), date: cloud.undo.back_saved ? ` (${when(cloud.undo.back_saved)})` : "" })}
          </p>
          <div className="row"><Button onClick={undo} busy={busy === "undo"} disabled={busy !== null || !cloud.beta}>{t("deshacer la última subida")}</Button></div>
        </div>
      ) : null}
    </section>
  );
}

export default XboxUpload;
