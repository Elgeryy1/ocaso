import { useEffect, useMemo, useRef, useState } from "react";
import { ask } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";
import { api, errText, fmtMB, ShopHistory, ShopOffer, ShopPack, ShopState } from "../api";
import { Button, Notice, PageHead, Segmented, Skeleton, useLoad } from "../ui";

// The mod store: a catalogue kept on GitHub (tienda/catalogo-3.json), filtered to what the port
// being played can load. Every mod is downloaded from its own GitHub release and checked against
// its SHA-256; what it needs comes first, after the player says yes to the list.

export const CATEGORY: Record<string, string> = {
  gameplay: "jugabilidad", vehicles: "vehículos", graphics: "gráficos", performance: "rendimiento", textures: "texturas",
  characters: "personajes", clothing: "ropa", sound: "sonido y música", roleplay: "roleplay", ai: "inteligencia artificial",
  combat: "combate", cameras: "cámaras", interface: "interfaz", controllers: "mandos", maps: "mapas e interiores",
  menus: "mod menús", frameworks: "frameworks", tools: "herramientas",
};

const FAVS = "ocaso-tienda-favoritos";
const DAY = 86_400_000;
type Tab = "explorar" | "instalados" | "packs" | "historial";
type Sort = "novedades" | "nombre" | "categoria";

function readFavs(): string[] {
  try { return JSON.parse(localStorage.getItem(FAVS) ?? "[]"); } catch { return []; }
}

function isNew(o: ShopOffer) {
  const d = Date.parse(o.build.date);
  return !Number.isNaN(d) && Date.now() - d < 14 * DAY;
}

/// A mod's picture, fetched by Ocaso from GitHub (the page never loads outside images).
function Picture({ page, url, alt, className }: { page: string; url?: string; alt: string; className: string }) {
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    setSrc(null);
    if (url) api.shopImage(page, url).then((s) => { if (live) setSrc(s); }).catch(() => undefined);
    return () => { live = false; };
  }, [page, url]);
  return src ? <img className={className} src={src} alt={alt} loading="lazy" /> : <div className={className + " shop-pic--empty"} aria-hidden="true" />;
}

export function Tienda({ running }: { running: boolean }) {
  const { data, error, loading, reload } = useLoad<ShopState>(() => api.shop());
  const [msg, setMsg] = useState<{ tone: "ok" | "error" | "warn"; text: string } | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [stage, setStage] = useState("");
  const [tab, setTab] = useState<Tab>("explorar");
  const [cat, setCat] = useState("destacados");
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<Sort>("novedades");
  const [onlyFavs, setOnlyFavs] = useState(false);
  const [favs, setFavs] = useState<string[]>(readFavs);
  const [open, setOpen] = useState<string | null>(null);
  const [history, setHistory] = useState<ShopHistory[] | null>(null);
  const msgRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!busy) return;
    const un = listen<[number, number, string]>("shop-progress", (e) => {
      const [done, total, what] = e.payload;
      setStage(total ? `${what}: ${Math.round((done / total) * 100)} %` : what);
    }).catch(() => () => undefined);
    return () => { setStage(""); un.then((f) => f()); };
  }, [busy]);
  useEffect(() => { if (tab === "historial") api.shopHistory().then(setHistory).catch(() => setHistory([])); }, [tab, busy]);
  useEffect(() => { if (msg) msgRef.current?.scrollIntoView({ block: "nearest" }); }, [msg]);

  const offers = data?.offers ?? [];
  const byId = (id: string) => offers.find((o) => o.id === id);
  const nameOf = (id: string) => byId(id)?.name ?? id;
  const toggleFav = (id: string) => {
    const next = favs.includes(id) ? favs.filter((x) => x !== id) : [...favs, id];
    setFavs(next);
    localStorage.setItem(FAVS, JSON.stringify(next));
  };

  /// Installs `ids` and what they need, after the player sees the whole list.
  async function installAll(ids: string[], label: string, version?: string) {
    setMsg(null);
    let order: string[];
    try { order = version ? ids : await api.shopPlan(ids); } catch (e) { setMsg({ tone: "error", text: errText(e) }); return; }
    if (order.length === 0) { setMsg({ tone: "ok", text: "Ya está todo instalado." }); return; }
    const extra = order.filter((id) => !ids.includes(id));
    if (extra.length || order.length > 1) {
      const lines = order.map((id, n) => `${n + 1}. ${nameOf(id)}${extra.includes(id) ? " (lo necesita)" : ""}`).join("\n");
      const ok = await ask(`Para ${label} se instala, en este orden:\n\n${lines}\n\nCada uno se baja de su GitHub y se comprueba antes. Se pueden quitar luego.`, { title: "Instalar", kind: "info", okLabel: "instalar", cancelLabel: "cancelar" });
      if (!ok) return;
    }
    const done: string[] = [];
    for (const id of order) {
      setBusy(id);
      try {
        done.push(await api.shopInstall(id, id === ids[0] ? version : undefined));
      } catch (e) {
        setBusy(null);
        setMsg({ tone: "error", text: `${done.length ? done.join(" ") + " " : ""}No se pudo instalar ${nameOf(id)}: ${errText(e)}${done.length ? " Lo instalado antes se queda." : ""}` });
        reload();
        return;
      }
    }
    setBusy(null);
    setMsg({ tone: "ok", text: done.join(" ") });
    reload();
  }

  async function remove(id: string, name: string) {
    const ok = await ask(`Se quitan los archivos de «${name}» de este port y, si sustituyó algo, vuelve lo que había. Sus ajustes guardados en la biblioteca se borran con él.`, { title: "Quitar mod", kind: "warning", okLabel: "quitar", cancelLabel: "cancelar" });
    if (!ok) return;
    setMsg(null);
    setBusy(id);
    try { setMsg({ tone: "ok", text: await api.shopRemove(id) }); reload(); }
    catch (e) { setMsg({ tone: "error", text: errText(e) }); }
    finally { setBusy(null); }
  }

  const cats = useMemo(() => Object.keys(CATEGORY).filter((c) => offers.some((o) => o.category === c && !o.experimental)), [offers]);
  const updates = offers.filter((o) => o.update);
  const mine = offers.filter((o) => o.installed);
  const q = query.trim().toLowerCase();
  const list = useMemo(() => {
    let v = offers.filter((o) => {
      if (onlyFavs && !favs.includes(o.id)) return false;
      if (q) return [o.name, o.author, o.about, o.about_en, CATEGORY[o.category] ?? ""].some((s) => s.toLowerCase().includes(q));
      if (cat === "destacados") return o.featured;
      if (cat === "novedades") return isNew(o);
      if (cat === "experimentales") return o.experimental;
      if (cat === "todos") return true;
      return o.category === cat && !o.experimental;
    });
    v = [...v].sort((a, b) => sort === "nombre" ? a.name.localeCompare(b.name, "es")
      : sort === "categoria" ? (CATEGORY[a.category] ?? "").localeCompare(CATEGORY[b.category] ?? "", "es") || a.name.localeCompare(b.name, "es")
      : b.build.date.localeCompare(a.build.date) || a.name.localeCompare(b.name, "es"));
    return v;
  }, [offers, q, cat, sort, onlyFavs, favs]);

  const who = data?.port_name ?? "tu port";
  const shown = open ? byId(open) : undefined;
  const disabled = running || busy !== null;

  return (
    <div className="page">
      <PageHead
        title="tienda"
        line={`Mods para ${who}: solo los que funcionan con él. Cada uno se baja de su propio GitHub y se comprueba antes de instalarlo.`}
        actions={<Button kind="quiet" onClick={reload} disabled={loading || busy !== null}>volver a mirar</Button>}
      />
      {running ? <Notice tone="warn">El juego está abierto: ciérralo para instalar o quitar mods.</Notice> : null}
      <div ref={msgRef}>{msg ? <Notice tone={msg.tone}>{msg.text}</Notice> : null}</div>
      {error ? <Notice tone="error">{error}</Notice> : null}
      {data?.error ? <Notice tone="warn">{data.error}</Notice> : null}
      {loading && !data ? <Skeleton rows={3} /> : null}
      {busy ? <p className="muted" role="status">{stage || `Preparando ${nameOf(busy)}…`}</p> : null}

      {shown ? (
        <ModSheet o={shown} nameOf={nameOf} fav={favs.includes(shown.id)} onFav={() => toggleFav(shown.id)} onBack={() => setOpen(null)}
          busy={busy} disabled={disabled}
          onInstall={(v) => installAll([shown.id], `instalar ${shown.name}${v ? ` ${v}` : ""}`, v)}
          onRemove={() => remove(shown.id, shown.name)} />
      ) : data ? (
        <>
          <Segmented name="Qué ver" value={tab} onChange={(v) => setTab(v as Tab)} options={[
            { value: "explorar", label: "explorar" },
            { value: "instalados", label: `instalados (${mine.length + data.orphans.length})${updates.length ? `, ${updates.length} por actualizar` : ""}` },
            { value: "packs", label: "packs" },
            { value: "historial", label: "historial" },
          ]} />

          {tab === "explorar" ? (
            <section className="stack" aria-label="Explorar la tienda">
              <div className="shop-bar">
                <label className="field shop-bar__search">
                  <span className="visually-hidden">Buscar</span>
                  <input className="input" type="search" placeholder="buscar por nombre, autor o lo que hace" value={query} onChange={(e) => setQuery(e.target.value)} />
                </label>
                <label className="field">
                  <span className="visually-hidden">Ordenar</span>
                  <span className="select"><select value={sort} onChange={(e) => setSort(e.target.value as Sort)}>
                    <option value="novedades">más recientes</option>
                    <option value="nombre">por nombre</option>
                    <option value="categoria">por categoría</option>
                  </select></span>
                </label>
                <label className="check-inline"><input type="checkbox" checked={onlyFavs} onChange={(e) => setOnlyFavs(e.target.checked)} /> solo favoritos</label>
              </div>
              {!q ? (
                <nav className="shop-cats" aria-label="Categorías">
                  {["destacados", "novedades", ...cats, "experimentales", "todos"].map((c) => (
                    <button key={c} type="button" className={"shop-cat" + (cat === c ? " is-on" : "")} aria-pressed={cat === c} onClick={() => setCat(c)}>{CATEGORY[c] ?? c}</button>
                  ))}
                </nav>
              ) : null}
              {cat === "experimentales" && !q ? <Notice tone="warn">Mods a medio hacer: pueden fallar o cambiar mucho entre versiones. Pruébalos en el sandbox.</Notice> : null}
              {list.length === 0 ? <div className="empty empty--inline"><p>{q ? "Nada coincide con esa búsqueda." : onlyFavs ? "Aún no tienes favoritos aquí: márcalos con la estrella en la ficha de un mod." : `Todavía no hay mods de esto para ${who}.`}</p></div> : (
                <div className="shop-grid">
                  {list.map((o) => <ModCard key={o.id} o={o} fav={favs.includes(o.id)} onOpen={() => setOpen(o.id)} />)}
                </div>
              )}
            </section>
          ) : null}

          {tab === "instalados" ? (
            <section className="stack" aria-label="Mods instalados">
              {updates.length > 1 ? <div className="row"><Button kind="primary" onClick={() => installAll(updates.map((o) => o.id), "actualizar todo")} disabled={disabled}>actualizar todo ({updates.length})</Button></div> : null}
              {mine.length + data.orphans.length === 0 ? <div className="empty empty--inline"><p>No tienes mods de la tienda en {who}.</p></div> : null}
              <div className="shop-grid">
                {mine.map((o) => <ModCard key={o.id} o={o} fav={favs.includes(o.id)} onOpen={() => setOpen(o.id)} />)}
              </div>
              {data.orphans.map((i) => (
                <article key={i.id} className="card stack">
                  <h3>{i.name} <span className="muted">{i.version}</span></h3>
                  <p className="muted">Instalado desde la tienda, pero ya no está en ella para {who} (su autor lo retiró o ya no es para este port). Puedes quitarlo.</p>
                  <div className="row"><Button kind="quiet" onClick={() => remove(i.id, i.name)} disabled={disabled}>quitar</Button></div>
                </article>
              ))}
            </section>
          ) : null}

          {tab === "packs" ? (
            <section className="stack" aria-label="Packs de mods">
              <p className="muted">Colecciones de mods que funcionan juntos. Antes de instalar ves la lista entera, con lo que cada uno necesita.</p>
              {data.packs.length === 0 ? <div className="empty empty--inline"><p>Todavía no hay packs para {who}.</p></div> : null}
              <div className="cards">
                {data.packs.map((p) => <PackCard key={p.id} p={p} nameOf={nameOf} disabled={disabled} onInstall={() => installAll(p.mods.filter((m) => !p.missing.includes(m)), `el pack ${p.name}`)} />)}
              </div>
            </section>
          ) : null}

          {tab === "historial" ? (
            <section className="stack" aria-label="Historial de la tienda">
              {history === null ? <Skeleton rows={2} /> : history.length === 0 ? <div className="empty empty--inline"><p>La tienda aún no ha hecho nada en {who}.</p></div> : (
                <div className="table-scroll">
                  <table className="table">
                    <thead><tr><th scope="col">cuándo</th><th scope="col">qué</th><th scope="col">mod</th><th scope="col">versión</th><th scope="col">resultado</th></tr></thead>
                    <tbody>
                      {history.map((h, n) => (
                        <tr key={n}>
                          <td>{h.when}</td>
                          <td>{h.action}</td>
                          <td>{h.name}</td>
                          <td>{h.from && h.from !== h.version ? `${h.from} a ${h.version}` : h.version}</td>
                          <td>{h.ok ? "hecho" : h.error}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              )}
            </section>
          ) : null}
        </>
      ) : null}
      <p className="muted">Los mods de la tienda también salen en «mods», donde eliges en qué perfil se cargan. Solo funcionan sin conexión, en tu partida.</p>
    </div>
  );
}

function ModCard({ o, fav, onOpen }: { o: ShopOffer; fav: boolean; onOpen: () => void }) {
  return (
    <button type="button" className="shop-card" onClick={onOpen} aria-label={`${o.name}: ver ficha`}>
      <Picture className="shop-pic" page={o.page} url={o.images[0]} alt="" />
      <span className="shop-card__body">
        <span className="shop-card__title">{o.name}{fav ? <span className="shop-card__fav" aria-label="favorito"> ★</span> : null}</span>
        <span className="shop-card__meta">{CATEGORY[o.category] ?? o.category}, de {o.author}</span>
        <span className="shop-card__line">{o.about}</span>
        <span className="row shop-card__pills">
          {o.update ? <span className="pill pill--sun">actualización</span> : o.installed ? <span className="pill pill--ok">instalado</span> : null}
          {isNew(o) ? <span className="pill">nuevo</span> : null}
          {o.experimental ? <span className="pill pill--bad">experimental</span> : null}
          {o.trainer ? <span className="pill">trucos</span> : null}
        </span>
      </span>
    </button>
  );
}

function ModSheet({ o, nameOf, fav, onFav, onBack, busy, disabled, onInstall, onRemove }: {
  o: ShopOffer; nameOf: (id: string) => string; fav: boolean; onFav: () => void; onBack: () => void;
  busy: string | null; disabled: boolean; onInstall: (version?: string) => void; onRemove: () => void;
}) {
  const [en, setEn] = useState(false);
  const [pic, setPic] = useState(0);
  const [ver, setVer] = useState(o.build.version);
  const here = o.installed !== "";
  const head = useRef<HTMLHeadingElement>(null);
  useEffect(() => { head.current?.focus(); }, [o.id]);
  return (
    <article className="shop-sheet stack" aria-labelledby="sheet-h">
      <div className="row"><Button kind="quiet" onClick={onBack}>volver a la tienda</Button></div>
      <div className="shop-sheet__top">
        <div className="stack">
          <Picture className="shop-pic shop-pic--big" page={o.page} url={o.images[pic]} alt={`${o.name}, imagen ${pic + 1}`} />
          {o.images.length > 1 ? (
            <div className="shop-thumbs" role="group" aria-label="Galería">
              {o.images.map((u, n) => (
                <button key={u} type="button" className={"shop-thumb" + (n === pic ? " is-on" : "")} aria-label={`imagen ${n + 1}`} aria-pressed={n === pic} onClick={() => setPic(n)}>
                  <Picture className="shop-pic" page={o.page} url={u} alt="" />
                </button>
              ))}
            </div>
          ) : null}
        </div>
        <div className="stack">
          <h2 id="sheet-h" ref={head} tabIndex={-1}>{o.name}</h2>
          <p className="muted">{CATEGORY[o.category] ?? o.category}, de <a href={o.page} target="_blank" rel="noreferrer">{o.author}</a></p>
          <p>{en && o.about_en ? o.about_en : o.about}</p>
          {(en ? o.how_en || o.how : o.how) ? <p><strong>{en ? "How to use it: " : "Cómo se usa: "}</strong>{en ? o.how_en || o.how : o.how}</p> : null}
          <div className="row">
            {o.about_en ? <Button kind="quiet" onClick={() => setEn(!en)}>{en ? "en español" : "in English"}</Button> : null}
            <Button kind="quiet" onClick={onFav}>{fav ? "★ quitar de favoritos" : "☆ añadir a favoritos"}</Button>
          </div>
          {o.experimental ? <Notice tone="warn">Experimental: puede fallar o cambiar mucho entre versiones. Pruébalo en el sandbox.</Notice> : null}
          {o.trainer ? <Notice tone="warn">Es un menú de trucos: se carga en historia y sandbox, nunca en co-op.</Notice> : null}
          {o.blocked ? <Notice tone="warn">{o.blocked}</Notice> : null}
          <div className="row">
            {!here ? <Button kind="primary" onClick={() => onInstall()} busy={busy === o.id} disabled={disabled || (!!o.blocked && o.requires.length === 0)}>instalar {o.build.version}</Button> : null}
            {o.update ? <Button kind="primary" onClick={() => onInstall()} busy={busy === o.id} disabled={disabled}>actualizar a {o.build.version}</Button> : null}
            {here ? <Button kind="quiet" onClick={onRemove} disabled={disabled}>quitar</Button> : null}
          </div>
        </div>
      </div>

      <dl className="readouts readouts--wide">
        <div className="readout"><dt>versión</dt><dd>{o.build.version}{o.build.date ? `, ${o.build.date}` : ""}{here ? ` (tienes la ${o.installed})` : ""}</dd></div>
        <div className="readout"><dt>licencia</dt><dd>{o.license}</dd></div>
        <div className="readout"><dt>tamaño</dt><dd>{o.build.size ? fmtMB(o.build.size) : "?"}</dd></div>
        <div className="readout"><dt>funciona con</dt><dd>{o.build.ports.map((p) => (p === "vodka" ? "VODKA" : "LarpCity")).join(" y ")}</dd></div>
        <div className="readout"><dt>necesita</dt><dd>{o.requires.length ? o.requires.map((r) => r.split("|").map(nameOf).join(" o ")).join(", ") : "nada más"}</dd></div>
        <div className="readout"><dt>no va junto a</dt><dd>{[...o.conflicts.map(nameOf), ...(o.loader ? [`otros mods con ${o.loader}`] : [])].join(", ") || "nada conocido"}</dd></div>
      </dl>

      {o.build.changelog ? <section className="stack"><h3>qué hay de nuevo</h3><p>{o.build.changelog}</p></section> : null}

      {o.versions.length > 1 ? (
        <section className="stack" aria-labelledby="vers-h">
          <h3 id="vers-h">otras versiones</h3>
          <p className="muted">Para volver a una anterior si la nueva te da problemas. Tus ajustes del mod se conservan.</p>
          <div className="row">
            <label className="field"><span className="visually-hidden">Versión</span>
              <span className="select"><select value={ver} onChange={(e) => setVer(e.target.value)}>
                {o.versions.map((v) => <option key={v} value={v}>{v}{v === o.installed ? " (la que tienes)" : v === o.build.version ? " (la última)" : ""}</option>)}
              </select></span>
            </label>
            <Button onClick={() => onInstall(ver)} busy={busy === o.id} disabled={disabled || ver === o.installed}>instalar esta versión</Button>
          </div>
        </section>
      ) : null}
      <p className="muted">Página del proyecto: <a href={o.page} target="_blank" rel="noreferrer">{o.page.replace("https://", "")}</a>. Se descarga de su propia publicación en GitHub y se comprueba su SHA-256 antes de instalar.</p>
    </article>
  );
}

function PackCard({ p, nameOf, disabled, onInstall }: { p: ShopPack; nameOf: (id: string) => string; disabled: boolean; onInstall: () => void }) {
  const total = p.mods.length - p.missing.length;
  return (
    <article className="card stack">
      <h3>{p.name}</h3>
      <p>{p.about}</p>
      <p className="muted">{p.mods.filter((m) => !p.missing.includes(m)).map(nameOf).join(", ")}.</p>
      {p.missing.length ? <p className="muted">No van con este port: {p.missing.join(", ")}.</p> : null}
      <div className="row">
        {p.installed >= total ? <span className="pill pill--ok">todo instalado</span> : <Button kind="primary" onClick={onInstall} disabled={disabled}>instalar el pack{p.installed ? ` (te faltan ${total - p.installed})` : ""}</Button>}
      </div>
    </article>
  );
}
