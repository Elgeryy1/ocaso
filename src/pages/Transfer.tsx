import { useEffect, useMemo, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";
import { api, errText, FoundSave, Overview, SaveScan, TransferState, XboxCode, XboxStatus } from "../api";
import { Button, Notice, PageHead, Skeleton } from "../ui";
import { XboxUpload } from "./XboxUpload";

// "Traer mi partida": from an Xbox (xbox.rs downloads the cloud save), a PS5 (ps5.rs converts a
// decrypted save), another port on this PC, or any folder or zip. Ocaso reads the save,
// checks its two parts belong together, zips what the destination has, writes, reads it back.

type From = "xbox" | "ps5" | "port" | "file";
type Msg = { tone: "ok" | "error" | "info" | "warn"; text: string } | null;

const SLOTS = [...Array.from({ length: 15 }, (_, i) => ({ id: `SARC${String(i).padStart(4, "0")}`, label: `Ranura ${i + 1}` })), { id: "SARC0015", label: "Autoguardado" }];
const when = (s: number) => (s ? new Date(s * 1000).toLocaleString("es-ES", { dateStyle: "medium", timeStyle: "short" }) : "");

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
  }).catch((e) => setMsg({ tone: "error", text: errText(e) }));
  // The latest handlers, for listeners registered once.
  const fromRef = useRef<From | null>(null);
  fromRef.current = from;
  const handlers = useRef({ ps5From: (_: string) => {} });
  useEffect(() => {
    load();
    api.xboxStatus().then(setXb).catch(() => undefined);
    const mb = (n: number) => (n / 1048576).toFixed(0);
    const un = listen<[number, number, string]>("transfer-progress", (e) => {
      const [d, t, what] = e.payload;
      setStage(t > 0 ? `${what}: ${mb(d)} de ${mb(t)} MB` : what);
    }).catch(() => () => undefined);
    // The Microsoft sign-in finished (or failed) in its window.
    const un2 = listen<{ ok: boolean; gamertag?: string; error?: string }>("xbox-login", (e) => {
      setXcode(null);
      if (e.payload.ok) {
        setXb({ signed_in: true, gamertag: e.payload.gamertag ?? "" });
        setMsg({ tone: "ok", text: `Sesión iniciada${e.payload.gamertag ? ` como ${e.payload.gamertag}` : ""}. Ya puedes bajar tu partida.` });
      } else setMsg({ tone: "error", text: e.payload.error ?? "No se pudo iniciar sesión." });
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
    try { await f(); } catch (e) { setMsg({ tone: "error", text: errText(e) }); } finally { setBusy(null); setStage(null); }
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
    if (!s.saves.length) setMsg({ tone: "warn", text: "No he encontrado partidas del juego ahí." + (s.warnings.length ? ` ${s.warnings.join(". ")}.` : "") });
  });

  const pickFolder = async () => {
    const dir = await open({ directory: true, title: "Carpeta con tu partida" });
    if (typeof dir === "string") read(dir);
  };
  const pickZip = async () => {
    const f = await open({ multiple: false, directory: false, title: "Zip con tu partida", filters: [{ name: "Zip", extensions: ["zip"] }] });
    if (typeof f === "string") read(f);
  };
  const ps5 = async () => {
    const f = await open({ multiple: false, directory: false, title: "Tu partida de PS5 descifrada (PPSA38500_saves_dec.zip)", filters: [{ name: "Zip", extensions: ["zip"] }] });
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
    setMsg({ tone: "ok", text: `Bajadas de tu Xbox: ${s.saves.filter((c) => c.story).length} partidas. Elige cuáles traer.` });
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
      setMsg({ tone: "ok", text: `Convertida: ${s.saves.filter((c) => c.story).length} partidas de PS5 listas para traer.` });
    });
  };
  handlers.current = { ps5From };

  const chosen = Object.entries(picks).filter(([, to]) => to);
  const dup = useMemo(() => { const t = chosen.map(([, to]) => to); return t.length !== new Set(t).size; }, [picks]);
  const doImport = () => run("import", async () => {
    const text = await api.transferImport(source!, target, chosen.map(([id, to]) => ({ id, to })));
    setMsg({ tone: "ok", text: `${text} Abre el juego y carga la partida para comprobarla.` });
    load();
    refresh();
  });

  const places = st?.places ?? [];
  const fromPlace = source?.startsWith("place:") ? source.slice(6) : null;
  const writable = places.filter((p) => p.writable && p.id !== fromPlace);
  const labelOf = (id: string) => places.find((p) => p.id === id || p.id.replace(/:/g, "-") === id)?.label ?? id;
  const sourceCards: { id: From; title: string; line: string }[] = [
    { id: "xbox", title: "Xbox Series", line: "Desde tu partida en la nube de Xbox." },
    { id: "ps5", title: "PS5", line: "Desde una copia descifrada de tu partida. En pruebas." },
    { id: "port", title: "Otro port de este PC", line: "LarpCity, VODKA, Darner, ReVIctory, VIctory o Mandy." },
    { id: "file", title: "Una carpeta o un zip", line: "Una copia que ya tengas." },
  ];

  return (
    <div className="page">
      <PageHead title="traer partida" line="Sigue en el PC por donde ibas en la consola o en otro port. Ocaso no cambia nada de la partida: la copia tal cual y guarda antes lo que tengas." />
      {running ? <Notice tone="warn">Cierra el juego para traer partidas.</Notice> : null}
      <div ref={msgRef}>{msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}</div>

      <section className="stack" aria-labelledby="from-h">
        <h2 id="from-h">¿de dónde viene?</h2>
        <div className="choice choice--4" role="radiogroup" aria-label="De dónde viene la partida">
          {sourceCards.map((c) => (
            <button key={c.id} type="button" role="radio" aria-checked={from === c.id} className={"card" + (from === c.id ? " card--active card--sun" : "")} onClick={() => { setFrom(c.id); setScan(null); setSource(null); setMsg(null); }}>
              <span className="card__title">{c.title}</span>
              <span className="card__line">{c.line}</span>
            </button>
          ))}
        </div>
      </section>

      {from === "xbox" ? (
        <section className="group" aria-labelledby="xbox-h">
          <h2 id="xbox-h">desde la Xbox</h2>
          <ol className="steps">
            <li><span>En la Xbox, <strong>guarda, cierra el juego</strong> y espera un par de minutos encendida, para que la partida suba a la nube.</span></li>
            <li><span>
              {xb?.signed_in ? (
                <>Sesión iniciada{xb.gamertag ? <> como <strong>{xb.gamertag}</strong></> : null}. <Button kind="quiet" onClick={() => api.xboxLogout().then(() => setXb({ signed_in: false, gamertag: "" }))}>cerrar sesión</Button></>
              ) : xcode ? (
                <>
                  En la ventana de Microsoft escribe este código y entra con tu cuenta de Xbox. Ocaso no ve tu contraseña.
                  <span className="xcode" aria-label="Código para Microsoft">{xcode.user_code}</span>
                  <span className="row"><Button onClick={() => api.inappSite("microsoft")}>abrir otra vez la ventana</Button><Button kind="quiet" onClick={() => { setXcode(null); api.xboxLogout(); }}>cancelar</Button></span>
                </>
              ) : (
                <>Inicia sesión con tu cuenta de Xbox. Se abre la página de Microsoft dentro de Ocaso y solo te pide un código.
                  <span className="row" style={{ marginTop: 8 }}><Button kind="primary" onClick={xboxLogin} busy={busy === "xlogin"}>iniciar sesión</Button></span>
                </>
              )}
            </span></li>
            <li><span>Baja tu partida de la nube. Solo se lee: en tu Xbox no cambia nada.
              <span className="row" style={{ marginTop: 8 }}>
                <Button kind={xb?.signed_in ? "primary" : "secondary"} onClick={xboxDownload} busy={busy === "xdown"} disabled={!xb?.signed_in || (busy !== null && busy !== "xdown")}>bajar mi partida</Button>
              </span>
              {busy === "xdown" && stage ? <span className="muted">{stage}…</span> : null}
            </span></li>
          </ol>
        </section>
      ) : null}

      {from === "xbox" && xb?.signed_in && ov.config.channel === "beta" ? (
        <XboxUpload places={places} gamertag={xb.gamertag} startPlace={`larp:${ov.config.active_port}:main`} running={running} stage={stage} />
      ) : null}

      {from === "ps5" ? (
        <section className="group" aria-labelledby="ps5-h">
          <h2 id="ps5-h">desde la PS5</h2>
          <Notice tone="info">En pruebas. Ocaso convierte la partida él mismo, sin otros programas: comprueba que la convertida sea idéntica a la de tu PS5 antes de traerla, y tu archivo de PS5 no se toca.</Notice>
          <ol className="steps">
            <li><span>Consigue tu partida <strong>descifrada</strong>, el archivo <code>PPSA38500_saves_dec.zip</code>:
              <ul className="plain" style={{ marginTop: 6 }}>
                <li><strong>PS5 sin jailbreak:</strong> pasa tu partida cifrada al PC, abre garlicsaves.com aquí, súbela y pulsa Decrypt. Al descargarla, Ocaso la convierte sola.
                  <span className="row" style={{ marginTop: 8 }}><Button onClick={() => run("garlic", () => api.inappSite("garlicsaves"))} busy={busy === "garlic"}>abrir garlicsaves.com</Button></span>
                </li>
                <li><strong>PS5 con jailbreak:</strong> Garlic Save Manager, pestaña BROWSE, Grand Theft Auto VI, ⋮, <strong>Export All Decrypted</strong>.</li>
              </ul>
            </span></li>
            <li><span>Si ya la tienes, elígela. «Export All Saves» no vale: sale cifrada y no se puede leer.
              <span className="row" style={{ marginTop: 8 }}><Button kind="primary" onClick={ps5} busy={busy === "ps5"} disabled={busy !== null}>elegir mi partida de PS5</Button></span>
              {busy === "ps5" && stage ? <span className="muted">{stage}…</span> : null}
            </span></li>
          </ol>
        </section>
      ) : null}

      {from === "port" ? (
        <section className="group" aria-labelledby="port-h">
          <h2 id="port-h">desde otro port</h2>
          {!st ? <Skeleton rows={2} /> : places.filter((p) => p.stories > 0).length === 0 ? <p className="muted">No he encontrado partidas en otros ports de este PC.</p> : (
            <ul className="plain">
              {places.filter((p) => p.stories > 0).map((p) => (
                <li key={p.id} className="row">
                  <span><strong>{p.label}</strong>, {p.stories} {p.stories === 1 ? "partida" : "partidas"}</span>
                  <Button kind="quiet" onClick={() => read(`place:${p.id}`)} busy={busy === "scan" && source === `place:${p.id}`}>elegir partidas</Button>
                  <Button kind="quiet" onClick={() => setMoveFrom(p.id)}>pasarlo todo</Button>
                </li>
              ))}
            </ul>
          )}
          {moveFrom ? (
            <div className="stack">
              <p>Pasar <strong>todo</strong> de {labelOf(moveFrom)} (partidas, perfil y ajustes guardados del juego) a:</p>
              <div className="row">
                {writable.filter((p) => p.id !== moveFrom).map((p) => (
                  <Button key={p.id} onClick={() => run("move", async () => { setMsg({ tone: "ok", text: await api.transferMoveAll(moveFrom, p.id) }); setMoveFrom(""); load(); })} busy={busy === "move"} disabled={running || busy !== null}>{p.label}</Button>
                ))}
                <Button kind="quiet" onClick={() => setMoveFrom("")}>cancelar</Button>
              </div>
            </div>
          ) : null}
        </section>
      ) : null}

      {from === "file" ? (
        <section className="group" aria-labelledby="file-h">
          <h2 id="file-h">desde una copia</h2>
          <p className="group__line">Vale cualquier copia: la carpeta de partidas de otro PC, un zip de «EXPORT SAVE», una descarga de la nube o archivos «Save Game Data» y «Save Game Header».</p>
          <div className="row"><Button onClick={pickFolder} busy={busy === "scan"}>elegir carpeta</Button><Button onClick={pickZip}>elegir zip</Button></div>
        </section>
      ) : null}

      {scan && scan.saves.length ? (
        <section className="group" aria-labelledby="pick-h">
          <h2 id="pick-h">elige qué traer y dónde</h2>
          <div className="row">
            <label className="field__label" htmlFor="tr-target">Llevar a</label>
            <select id="tr-target" className="select" value={target} onChange={(e) => setTarget(e.target.value)}>
              {writable.map((p) => <option key={p.id} value={p.id}>{p.label}</option>)}
            </select>
          </div>
          <ul className="plain">
            {scan.saves.filter((c) => c.story || c.name.startsWith("sin-nombre")).map((c) => {
              const to = picks[c.id] ?? "";
              const there = current.find((x) => x.name === to);
              return (
                <li key={c.id} className="check" style={{ gridTemplateColumns: "auto 1fr auto" }}>
                  <input type="checkbox" aria-label={`Traer ${c.title || c.label}`} checked={!!to} disabled={!c.ok} onChange={(e) => setPicks((p) => ({ ...p, [c.id]: e.target.checked ? (c.story ? c.name : "SARC0000") : "" }))} />
                  <div className="check__body">
                    <h3 className="check__title">{c.title || c.label}</h3>
                    <p>{c.label}{c.saved ? `, ${when(c.saved)}` : ""}. {c.kind}.</p>
                    {!c.ok ? <p className="muted">No se puede traer: {c.problems.join("; ")}.</p> : to && there ? <p className="muted">Sustituye a «{there.title || there.label}» (queda guardada en una copia).</p> : null}
                  </div>
                  <select className="select" aria-label="Ranura de destino" value={to} disabled={!c.ok || !to} onChange={(e) => setPicks((p) => ({ ...p, [c.id]: e.target.value }))}>
                    {SLOTS.map((s) => <option key={s.id} value={s.id}>{s.label}</option>)}
                  </select>
                </li>
              );
            })}
          </ul>
          {dup ? <Notice tone="warn">Dos partidas van a la misma ranura: cambia una.</Notice> : null}
          {scan.warnings.length ? <p className="muted">{scan.warnings.join(". ")}.</p> : null}
          <div className="row">
            <Button kind="primary" big onClick={doImport} busy={busy === "import"} disabled={running || busy !== null || !chosen.length || dup || !target}>
              traer {chosen.length} {chosen.length === 1 ? "partida" : "partidas"}
            </Button>
          </div>
        </section>
      ) : null}

      {st && st.backups.length ? (
        <section className="group" aria-labelledby="bk-h">
          <h2 id="bk-h">si algo no va bien</h2>
          <p className="group__line">Antes de cada cambio Ocaso guarda lo que había. Volver a una copia también guarda antes lo de ahora.</p>
          <ul className="plain">
            {st.backups.slice(0, 8).map((b) => (
              <li key={b.place + b.file} className="row">
                <span><strong>{labelOf(b.place)}</strong>: {b.file.replace(/\.zip$/, "")}</span>
                <Button kind="quiet" onClick={() => { if (window.confirm(`¿Dejar ${labelOf(b.place)} como estaba en esa copia?`)) run("restore", async () => { setMsg({ tone: "ok", text: await api.transferRestore(b.place, b.file) }); load(); }); }} disabled={running || busy !== null}>volver a esta</Button>
              </li>
            ))}
          </ul>
        </section>
      ) : null}
    </div>
  );
}
