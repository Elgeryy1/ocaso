import { useEffect, useMemo, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";
import { api, errText, FoundSave, Overview, SaveScan, TransferState, XboxCode, XboxStatus } from "../api";
import { LOCALE, t } from "../i18n";
import { Button, Notice, PageHead, Skeleton } from "../ui";
import { ask } from "../confirm";

// "Traer mi partida": from an Xbox (xbox.rs downloads the cloud save), a PS5 (ps5.rs converts a
// decrypted save), another port on this PC, or any folder or zip. Ocaso reads the save,
// checks its two parts belong together, zips what the destination has, writes, reads it back.

type From = "xbox" | "ps5" | "port" | "file";
type Msg = { tone: "ok" | "error" | "info" | "warn"; text: string } | null;

const SLOTS = [...Array.from({ length: 15 }, (_, i) => ({ id: `SARC${String(i).padStart(4, "0")}`, label: t("Ranura {n}", { n: i + 1 }) })), { id: "SARC0015", label: t("Autoguardado") }];
const when = (s: number) => (s ? new Date(s * 1000).toLocaleString(LOCALE, { dateStyle: "medium", timeStyle: "short" }) : "");

export function Transfer({ ov, refresh }: { ov: Overview; refresh: () => void }) {
  const running = !!ov.running_pid;
  const [st, setSt] = useState<TransferState | null>(null);
  const [from, setFrom] = useState<From | null>(null);
  const [source, setSource] = useState<string | null>(null);
  const [scan, setScan] = useState<SaveScan | null>(null);
  const [target, setTarget] = useState<string>("");
  const [current, setCurrent] = useState<FoundSave[]>([]);
  const [picks, setPicks] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState<string | null>(null);
  const [msg, setMsg] = useState<Msg>(null);
  const [stage, setStage] = useState<string | null>(null);
  const [moveFrom, setMoveFrom] = useState("");
  const [xb, setXb] = useState<XboxStatus | null>(null);
  const [xcode, setXcode] = useState<XboxCode | null>(null);

  const load = () => api.transferState().then((s) => {
    setSt(s);
    setTarget((t) => t || s.places.find((p) => p.writable && p.id.startsWith(`larp:${ov.config.active_port}:main`))?.id || s.places.find((p) => p.writable)?.id || "");
  }).catch((e) => setMsg({ tone: "error", text: t(errText(e)) }));
  // The latest handlers, for listeners registered once.
  const fromRef = useRef<From | null>(null);
  fromRef.current = from;
  const handlers = useRef({ ps5From: (_: string) => {} });
  useEffect(() => {
    load();
    api.xboxStatus().then(setXb).catch(() => undefined);
    const mb = (n: number) => (n / 1048576).toFixed(0);
    const un = listen<[number, number, string]>("transfer-progress", (e) => {
      const [d, total, what] = e.payload;
      setStage(total > 0 ? t("{what}: {done} de {total} MB", { what: t(what), done: mb(d), total: mb(total) }) : t(what));
    }).catch(() => () => undefined);
    // The Microsoft sign-in finished (or failed) in its window.
    const un2 = listen<{ ok: boolean; gamertag?: string; error?: string }>("xbox-login", (e) => {
      setXcode(null);
      if (e.payload.ok) {
        setXb({ signed_in: true, gamertag: e.payload.gamertag ?? "" });
        setMsg({ tone: "ok", text: e.payload.gamertag ? t("Sesión iniciada como {name}. Ya puedes bajar tu partida.", { name: e.payload.gamertag }) : t("Sesión iniciada. Ya puedes bajar tu partida.") });
      } else setMsg({ tone: "error", text: e.payload.error ? t(e.payload.error) : t("No se pudo iniciar sesión.") });
    }).catch(() => () => undefined);
    // A decrypted PS5 save downloaded in the garlicsaves.com window goes straight to the converter.
    const un3 = listen<string>("inapp-download", (e) => { if (fromRef.current === "ps5" && e.payload.toLowerCase().endsWith(".zip")) handlers.current.ps5From(e.payload); }).catch(() => () => undefined);
    return () => { un.then((f) => f()); un2.then((f) => f()); un3.then((f) => f()); };
  }, []);
  // What changes after a click is often below the fold: bring it into view.
  const msgRef = useRef<HTMLDivElement>(null);
  const smooth = (): ScrollBehavior => (window.matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth");
  useEffect(() => { if (msg) msgRef.current?.scrollIntoView({ behavior: smooth(), block: "nearest" }); }, [msg]);
  useEffect(() => { if (scan?.saves.length) document.getElementById("pick-h")?.scrollIntoView({ behavior: smooth(), block: "start" }); }, [scan]);
  useEffect(() => { if (target) api.transferPlaceSaves(target).then(setCurrent).catch(() => setCurrent([])); }, [target, busy]);

  const run = async (key: string, f: () => Promise<unknown>) => {
    setBusy(key);
    setMsg(null);
    try { await f(); } catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); } finally { setBusy(null); setStage(null); }
  };

  const read = (src: string) => run("scan", async () => {
    const s = await api.transferScan(src);
    setSource(src);
    setScan(s);
    // Bringing saves from a place to that same place would only copy them onto themselves.
    if (src === `place:${target}`) {
      const other = st?.places.find((p) => p.writable && p.id !== target && p.id.startsWith(`larp:${ov.config.active_port}:`))?.id ?? st?.places.find((p) => p.writable && p.id !== target)?.id ?? "";
      setTarget(other);
    }
    const free = SLOTS.map((x) => x.id);
    const next: Record<string, string> = {};
    s.saves.filter((c) => c.ok && (c.story || c.name.startsWith("sin-nombre"))).forEach((c) => {
      next[c.id] = c.story ? c.name : free.find((f) => !Object.values(next).includes(f) && !s.saves.some((o) => o.name === f)) ?? "";
    });
    setPicks(next);
    if (!s.saves.length) setMsg({ tone: "warn", text: t("No he encontrado partidas del juego ahí.") + (s.warnings.length ? ` ${s.warnings.map((w) => t(w)).join(". ")}.` : "") });
  });

  const pickFolder = async () => {
    const dir = await open({ directory: true, title: t("Carpeta con tu partida") });
    if (typeof dir === "string") read(dir);
  };
  const pickZip = async () => {
    const f = await open({ multiple: false, directory: false, title: t("Zip con tu partida"), filters: [{ name: "Zip", extensions: ["zip"] }] });
    if (typeof f === "string") read(f);
  };
  const ps5 = async () => {
    const f = await open({ multiple: false, directory: false, title: t("Tu partida de PS5 descifrada (PPSA38500_saves_dec.zip)"), filters: [{ name: "Zip", extensions: ["zip"] }] });
    if (typeof f === "string") await ps5From(f);
  };
  const xboxLogin = () => run("xlogin", async () => {
    const c = await api.xboxLogin();
    setXcode(c);
    await api.inappSite("microsoft");
  });
  const xboxDownload = () => run("xdown", async () => {
    const dir = await api.xboxDownload();
    const s = await api.transferScan(dir);
    setSource(dir);
    setScan(s);
    const next: Record<string, string> = {};
    s.saves.filter((c) => c.ok && c.story).forEach((c) => { next[c.id] = c.name; });
    setPicks(next);
    setMsg({ tone: "ok", text: t("Bajadas de tu Xbox: {n} partidas. Elige cuáles traer.", { n: s.saves.filter((c) => c.story).length }) });
  });
  const ps5From = async (f: string) => {
    await run("ps5", async () => {
      const zip = await api.transferPs5(f);
      const s = await api.transferScan(zip);
      setSource(zip);
      setScan(s);
      const next: Record<string, string> = {};
      s.saves.filter((c) => c.ok && c.story).forEach((c) => { next[c.id] = c.name; });
      setPicks(next);
      setMsg({ tone: "ok", text: t("Convertida: {n} partidas de PS5 listas para traer.", { n: s.saves.filter((c) => c.story).length }) });
    });
  };
  handlers.current = { ps5From };

  const chosen = Object.entries(picks).filter(([, to]) => to);
  const dup = useMemo(() => { const tos = chosen.map(([, to]) => to); return tos.length !== new Set(tos).size; }, [picks]);
  const doImport = () => run("import", async () => {
    const text = await api.transferImport(source!, target, chosen.map(([id, to]) => ({ id, to })));
    setMsg({ tone: "ok", text: `${t(text)} ${t("Abre el juego y carga la partida para comprobarla.")}` });
    load();
    refresh();
  });

  const places = st?.places ?? [];
  const fromPlace = source?.startsWith("place:") ? source.slice(6) : null;
  const writable = places.filter((p) => p.writable && p.id !== fromPlace);
  const labelOf = (id: string) => places.find((p) => p.id === id || p.id.replace(/:/g, "-") === id)?.label ?? id;
  const sourceCards: { id: From; title: string; line: string }[] = [
    { id: "xbox", title: "Xbox Series", line: t("Desde tu partida en la nube de Xbox.") },
    { id: "ps5", title: "PS5", line: t("Desde una copia descifrada de tu partida. En pruebas.") },
    { id: "port", title: t("Otro port de este PC"), line: t("LarpCity, VODKA, Darner, ReVIctory, VIctory o Mandy.") },
    { id: "file", title: t("Una carpeta o un zip"), line: t("Una copia que ya tengas.") },
  ];

  return (
    <div className="page">
      <PageHead title={t("traer")} line={t("Sigue en el PC por donde ibas en la consola o en otro port. Ocaso no cambia nada de la partida: la copia tal cual y guarda antes lo que tengas.")} />
      {running ? <Notice tone="warn">{t("Cierra el juego para traer partidas.")}</Notice> : null}
      <div ref={msgRef}>{msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}</div>

      <section className="stack" aria-labelledby="from-h">
        <h2 id="from-h">{t("¿de dónde viene?")}</h2>
        <div className="choice choice--4" role="group" aria-label={t("De dónde viene la partida")}>
          {sourceCards.map((c) => (
            <button key={c.id} type="button" aria-pressed={from === c.id} className={"card" + (from === c.id ? " card--active card--sun" : "")} onClick={() => { setFrom(c.id); setScan(null); setSource(null); setMsg(null); }}>
              <span className="card__title">{c.title}</span>
              <span className="card__line">{c.line}</span>
            </button>
          ))}
        </div>
      </section>

      {from === "xbox" ? (
        <section className="group" aria-labelledby="xbox-h">
          <h2 id="xbox-h">{t("desde la Xbox")}</h2>
          <ol className="steps">
            <li><span>{t("En la Xbox,")} <strong>{t("guarda, cierra el juego")}</strong> {t("y espera un par de minutos encendida, para que la partida suba a la nube.")}</span></li>
            <li><span>
              {xb?.signed_in ? (
                <>{t("Sesión iniciada")}{xb.gamertag ? <> {t("como")} <strong>{xb.gamertag}</strong></> : null}. <Button kind="quiet" onClick={() => api.xboxLogout().then(() => setXb({ signed_in: false, gamertag: "" })).catch((e) => setMsg({ tone: "error", text: t(errText(e)) }))}>{t("cerrar sesión")}</Button></>
              ) : xcode ? (
                <>
                  {t("En la ventana de Microsoft escribe este código y entra con tu cuenta de Xbox. Ocaso no ve tu contraseña.")}
                  <span className="xcode" aria-label={t("Código para Microsoft")}>{xcode.user_code}</span>
                  <span className="row"><Button onClick={() => api.inappSite("microsoft").catch((e) => setMsg({ tone: "error", text: t(errText(e)) }))}>{t("abrir otra vez la ventana")}</Button><Button kind="quiet" onClick={() => { setXcode(null); api.xboxLogout().catch(() => undefined); }}>{t("cancelar")}</Button></span>
                </>
              ) : (
                <>{t("Inicia sesión con tu cuenta de Xbox. Se abre la página de Microsoft dentro de Ocaso y solo te pide un código.")}
                  <span className="row"><Button kind="primary" onClick={xboxLogin} busy={busy === "xlogin"}>{t("iniciar sesión")}</Button></span>
                </>
              )}
            </span></li>
            <li><span>{t("Baja tu partida de la nube. Solo se lee: en tu Xbox no cambia nada.")}
              <span className="row">
                <Button kind={xb?.signed_in ? "primary" : "secondary"} onClick={xboxDownload} busy={busy === "xdown"} disabled={!xb?.signed_in || (busy !== null && busy !== "xdown")}>{t("bajar mi partida")}</Button>
              </span>
              {busy === "xdown" && stage ? <span className="muted">{t(stage)}…</span> : null}
            </span></li>
          </ol>
        </section>
      ) : null}

      {from === "xbox" && xb?.signed_in ? (
        <p className="muted">{t("¿Quieres llevar una partida del PC a la Xbox?")} <a href="#partidas/subir">{t("subir a Xbox")}</a></p>
      ) : null}

      {from === "ps5" ? (
        <section className="group" aria-labelledby="ps5-h">
          <h2 id="ps5-h">{t("desde la PS5")}</h2>
          <Notice tone="info">{t("En pruebas. Ocaso convierte la partida él mismo, sin otros programas: comprueba que la convertida sea idéntica a la de tu PS5 antes de traerla, y tu archivo de PS5 no se toca.")}</Notice>
          <ol className="steps">
            <li><span>{t("Consigue tu partida")} <strong>{t("descifrada")}</strong>, {t("el archivo")} <code>PPSA38500_saves_dec.zip</code>:
              <ul className="plain plain--spaced">
                <li><strong>{t("PS5 sin jailbreak:")}</strong> {t("pasa tu partida cifrada al PC, abre garlicsaves.com aquí, súbela y pulsa Decrypt. Al descargarla, Ocaso la convierte sola.")}
                  <span className="row"><Button onClick={() => run("garlic", () => api.inappSite("garlicsaves"))} busy={busy === "garlic"}>{t("abrir garlicsaves.com")}</Button></span>
                </li>
                <li><strong>{t("PS5 con jailbreak:")}</strong> {t("Garlic Save Manager, pestaña BROWSE, Grand Theft Auto VI, ⋮,")} <strong>Export All Decrypted</strong>.</li>
              </ul>
            </span></li>
            <li><span>{t("Si ya la tienes, elígela. «Export All Saves» no vale: sale cifrada y no se puede leer.")}
              <span className="row"><Button kind="primary" onClick={ps5} busy={busy === "ps5"} disabled={busy !== null}>{t("elegir mi partida de PS5")}</Button></span>
              {busy === "ps5" && stage ? <span className="muted">{t(stage)}…</span> : null}
            </span></li>
          </ol>
        </section>
      ) : null}

      {from === "port" ? (
        <section className="group" aria-labelledby="port-h">
          <h2 id="port-h">{t("desde otro port")}</h2>
          {!st ? <Skeleton rows={2} /> : places.filter((p) => p.stories > 0).length === 0 ? <p className="muted">{t("No he encontrado partidas en otros ports de este PC.")}</p> : (
            <ul className="plain">
              {places.filter((p) => p.stories > 0).map((p) => (
                <li key={p.id} className="row">
                  <span><strong>{p.label}</strong>, {p.stories} {p.stories === 1 ? t("partida") : t("partidas")}</span>
                  <Button kind="quiet" onClick={() => read(`place:${p.id}`)} busy={busy === "scan" && source === `place:${p.id}`}>{t("elegir partidas")}</Button>
                  <Button kind="quiet" onClick={() => setMoveFrom(p.id)}>{t("pasarlo todo")}</Button>
                </li>
              ))}
            </ul>
          )}
          {moveFrom ? (
            <div className="stack">
              <p>{t("Pasar todo de {place} (partidas, perfil y ajustes guardados del juego) a:", { place: labelOf(moveFrom) })}</p>
              <div className="row">
                {writable.filter((p) => p.id !== moveFrom).map((p) => (
                  <Button key={p.id} onClick={() => run("move", async () => { setMsg({ tone: "ok", text: t(await api.transferMoveAll(moveFrom, p.id)) }); setMoveFrom(""); load(); })} busy={busy === "move"} disabled={running || busy !== null}>{p.label}</Button>
                ))}
                <Button kind="quiet" onClick={() => setMoveFrom("")}>{t("cancelar")}</Button>
              </div>
            </div>
          ) : null}
        </section>
      ) : null}

      {from === "file" ? (
        <section className="group" aria-labelledby="file-h">
          <h2 id="file-h">{t("desde una copia")}</h2>
          <p className="group__line">{t("Vale cualquier copia: la carpeta de partidas de otro PC, un zip de «EXPORT SAVE», una descarga de la nube o archivos «Save Game Data» y «Save Game Header».")}</p>
          <div className="row"><Button onClick={pickFolder} busy={busy === "scan"}>{t("elegir carpeta")}</Button><Button onClick={pickZip}>{t("elegir zip")}</Button></div>
        </section>
      ) : null}

      {scan && scan.saves.length ? (
        <section className="group" aria-labelledby="pick-h">
          <h2 id="pick-h">{t("elige qué traer y dónde")}</h2>
          <div className="row">
            <label className="field__label" htmlFor="tr-target">{t("Llevar a")}</label>
            <div className="select">
              <select id="tr-target" value={target} onChange={(e) => setTarget(e.target.value)}>
                {writable.map((p) => <option key={p.id} value={p.id}>{p.label}</option>)}
              </select>
            </div>
          </div>
          <ul className="plain">
            {scan.saves.filter((c) => c.story || c.name.startsWith("sin-nombre")).map((c) => {
              const to = picks[c.id] ?? "";
              const there = current.find((x) => x.name === to);
              return (
                <li key={c.id} className="check check--pick">
                  <input type="checkbox" aria-label={t("Traer {name}", { name: c.title || t(c.label) })} checked={!!to} disabled={!c.ok} onChange={(e) => setPicks((p) => ({ ...p, [c.id]: e.target.checked ? (c.story ? c.name : "SARC0000") : "" }))} />
                  <div className="check__body">
                    <h3 className="check__title">{c.title || t(c.label)}</h3>
                    <p>{t(c.label)}{c.saved ? `, ${when(c.saved)}` : ""}. {t(c.kind)}.</p>
                    {!c.ok ? <p className="muted">{t("No se puede traer: {why}.", { why: c.problems.map((p) => t(p)).join("; ") })}</p> : to && there ? <p className="muted">{t("Sustituye a «{name}» (queda guardada en una copia).", { name: there.title || t(there.label) })}</p> : null}
                  </div>
                  <div className="select">
                    <select aria-label={t("Ranura de destino")} value={to} disabled={!c.ok || !to} onChange={(e) => setPicks((p) => ({ ...p, [c.id]: e.target.value }))}>
                      {SLOTS.map((s) => <option key={s.id} value={s.id}>{s.label}</option>)}
                    </select>
                  </div>
                </li>
              );
            })}
          </ul>
          {dup ? <Notice tone="warn">{t("Dos partidas van a la misma ranura: cambia una.")}</Notice> : null}
          {scan.warnings.length ? <p className="muted">{scan.warnings.map((w) => t(w)).join(". ")}.</p> : null}
          <div className="row">
            <Button kind="primary" big onClick={doImport} busy={busy === "import"} disabled={running || busy !== null || !chosen.length || dup || !target}>
              {t("traer {n} {saves}", { n: chosen.length, saves: chosen.length === 1 ? t("partida") : t("partidas") })}
            </Button>
          </div>
        </section>
      ) : null}

    </div>
  );
}

/** Partidas, «copias»: what was there before each save was brought, to go back to it. */
export function TransferBackups({ running }: { running: boolean }) {
  const [st, setSt] = useState<TransferState | null>(null);
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<Msg>(null);
  const load = () => api.transferState().then(setSt).catch((e) => setMsg({ tone: "error", text: t(errText(e)) }));
  useEffect(() => { load(); }, []);
  const labelOf = (id: string) => st?.places.find((p) => p.id === id || p.id.replace(/:/g, "-") === id)?.label ?? id;
  const restore = async (place: string, file: string) => {
    if (!(await ask(t("¿Dejar {place} como estaba en esa copia?", { place: labelOf(place) }), { kind: "warning", okLabel: t("volver a esta"), cancelLabel: t("cancelar") }))) return;
    setBusy(true);
    setMsg(null);
    try { setMsg({ tone: "ok", text: t(await api.transferRestore(place, file)) }); load(); }
    catch (e) { setMsg({ tone: "error", text: t(errText(e)) }); }
    finally { setBusy(false); }
  };
  if (!st?.backups.length && !msg) return null;
  return (
    <section className="group" aria-labelledby="bk-h">
      <h2 id="bk-h">{t("antes de traer partidas")}</h2>
      <p className="group__line">{t("Antes de cada cambio Ocaso guarda lo que había. Volver a una copia también guarda antes lo de ahora.")}</p>
      {msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}
      <ul className="plain">
        {(st?.backups ?? []).slice(0, 8).map((b) => (
          <li key={b.place + b.file} className="row">
            <span><strong>{labelOf(b.place)}</strong>: {b.file.replace(/\.zip$/, "")}</span>
            <Button kind="quiet" onClick={() => restore(b.place, b.file)} disabled={running || busy}>{t("volver a esta")}</Button>
          </li>
        ))}
      </ul>
    </section>
  );
}
