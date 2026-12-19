import { Component, createContext, KeyboardEvent, ReactNode, useContext, useEffect, useId, useRef, useState } from "react";
import { valueLabel } from "./labels";
import { t } from "./i18n";
import { Icon, IconName } from "./icons";

export function Field({ label, hint, children, htmlFor }: { label: string; hint?: ReactNode; children: ReactNode; htmlFor?: string }) {
  return (
    <div className="field">
      <label className="field__label" htmlFor={htmlFor}>{label}</label>
      {children}
      <p className="field__hint">{hint ?? " "}</p>
    </div>
  );
}

export function Select({
  id, value, options, onChange, disabled, unavailable, labels,
}: {
  id: string; value: string; options: string[]; onChange: (v: string) => void; disabled?: boolean;
  unavailable?: Set<string>; labels?: (v: string) => string;
}) {
  const lab = labels ?? valueLabel;
  const opts = options.includes(value) ? options : [value, ...options];
  return (
    <div className="select">
      <select id={id} value={value} disabled={disabled} onChange={(e) => onChange(e.target.value)}>
        {opts.map((o) => (
          <option key={o} value={o} disabled={unavailable?.has(o)}>
            {lab(o)}{unavailable?.has(o) ? t(" (no disponible)") : ""}
          </option>
        ))}
      </select>
    </div>
  );
}

export function Segmented({
  name, value, options, onChange, disabled, labelledBy,
}: { name: string; value: string; options: { value: string; label: string }[]; onChange: (v: string) => void; disabled?: boolean; labelledBy?: string }) {
  return (
    <div className="segmented" role="radiogroup" aria-label={labelledBy ? undefined : name} aria-labelledby={labelledBy}>
      {options.map((o) => (
        <label key={o.value} className={"segmented__item" + (o.value === value ? " is-on" : "")}>
          <input type="radio" name={name} value={o.value} checked={o.value === value} disabled={disabled} onChange={() => onChange(o.value)} />
          <span>{o.label}</span>
        </label>
      ))}
    </div>
  );
}

/** `ariaLabel`: a fuller name for screen readers when the visible label alone is ambiguous (one per row of a table). */
export function Toggle({ id, checked, onChange, label, disabled, ariaLabel }: { id: string; checked: boolean; onChange: (v: boolean) => void; label: string; disabled?: boolean; ariaLabel?: string }) {
  return (
    <label className="toggle" htmlFor={id}>
      <input id={id} type="checkbox" role="switch" checked={checked} disabled={disabled} aria-label={ariaLabel} onChange={(e) => onChange(e.target.checked)} />
      <span className="toggle__track" aria-hidden="true"><span className="toggle__thumb" /></span>
      <span className="toggle__label">{label}</span>
    </label>
  );
}

export function Button({
  children, onClick, kind = "secondary", disabled, busy, type = "button", title, big, xl, icon, expanded, controls,
}: {
  children: ReactNode; onClick?: () => void; kind?: "primary" | "secondary" | "quiet" | "danger"; disabled?: boolean;
  busy?: boolean; type?: "button" | "submit"; title?: string; big?: boolean; xl?: boolean; icon?: IconName; expanded?: boolean; controls?: string;
}) {
  // While busy the button stays focusable (aria-disabled, clicks ignored), even if the page also
  // disables it: a disabled button drops the focus to the page, and keyboard and pad players
  // would start over from the top.
  return (
    <button type={type} className={`btn btn--${kind}${big ? " btn--big" : ""}${xl ? " btn--xl" : ""}`} disabled={disabled && !busy}
      onClick={(e) => { if (busy) { e.preventDefault(); return; } onClick?.(); }}
      aria-disabled={busy || undefined} aria-busy={busy || undefined} aria-expanded={expanded} aria-controls={controls} title={title}>
      {busy ? <span className="spinner keep-motion" aria-hidden="true" /> : icon ? <Icon name={icon} size={xl ? undefined : "sm"} /> : null}
      <span>{children}</span>
    </button>
  );
}

export function Notice({ tone = "info", children }: { tone?: "info" | "warn" | "error" | "ok"; children: ReactNode }) {
  return (
    <div className={`notice notice--${tone}`} role={tone === "error" ? "alert" : "status"}>
      {children}
    </div>
  );
}

export function Skeleton({ rows = 4 }: { rows?: number }) {
  return (
    <div className="skeleton" aria-hidden="true">
      {Array.from({ length: rows }).map((_, i) => <div key={i} className="skeleton__row" />)}
    </div>
  );
}

/* ---------- el cielo ---------- */

// The coastal city of the sky: blocks with antennas, a low stretch with palm trees, a few towers,
// and windows that light up at night (--lights). Drawn once, the same for every sky.
function rng(seed: number) {
  return () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let x = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    x = (x + Math.imul(x ^ (x >>> 7), 61 | x)) ^ x;
    return ((x ^ (x >>> 14)) >>> 0) / 4294967296;
  };
}
const CITY = (() => {
  const r = rng(7);
  const int = (a: number, b: number) => a + Math.floor(r() * (b - a + 1));
  const pick = <T,>(xs: T[]) => xs[Math.floor(r() * xs.length)];
  const d = ["M0 200"];
  const wins: [number, number][] = [];
  let x = 0;
  while (x < 1200) {
    const w = int(26, 64);
    let h = 600 < x && x < 740 ? int(18, 40) : pick([40, 55, 70, 90, 110, 130, 150]);
    if (760 < x && x < 900) h = pick([150, 170, 185]);
    const top = 200 - h;
    if (h > 60 && r() > 0.25) {
      const ax = x + Math.floor(w / 2);
      d.push(`V${top}H${ax - 1}V${top - 14}H${ax + 1}V${top}H${x + w}`);
    } else d.push(`V${top}H${x + w}`);
    for (let wy = top + 8; wy < 196; wy += 11) for (let wx = x + 5; wx < x + w - 5; wx += 9) if (r() < 0.18) wins.push([wx, wy]);
    x += w + pick([0, 0, 4, 10]);
    d.push("V200");
  }
  d.push("H1200V200Z");
  const palms = [[620, 120, 10], [668, 96, -6], [716, 132, 14], [1120, 110, -10]].map(([px, ph, lean]) => {
    const tx = px + lean, ty = 200 - ph;
    return {
      trunk: `M${px} 200 Q${px + lean * 0.2} ${200 - ph * 0.5} ${tx} ${ty}`,
      leaves: `M${tx} ${ty} q-30 -12 -54 10M${tx} ${ty} q30 -14 54 8M${tx} ${ty} q-14 -28 -40 -30M${tx} ${ty} q16 -28 42 -26M${tx} ${ty} q-2 -22 6 -38`,
    };
  });
  return { path: d.join(""), wins, palms };
})();

/** The sky's layers, behind whatever is inside a `.sky` box. Decorative: hidden from screen readers. */
export function Sky() {
  return (
    <div className="sky__layers" aria-hidden="true">
      <div className="sky__stars" />
      <div className="sky__moon" />
      <div className="sky__glow" />
      <div className="sky__sunwrap"><div className="sky__sun" /></div>
      <div className="sky__sea" />
      <svg className="sky__city" viewBox="0 0 1200 200" preserveAspectRatio="xMidYMax slice" focusable="false">
        <path fill="currentColor" d={CITY.path} />
        {CITY.palms.map((p, i) => (
          <g key={i} stroke="currentColor" fill="none" strokeLinecap="round">
            <path d={p.trunk} strokeWidth="5" />
            <path d={p.leaves} strokeWidth="4.5" />
          </g>
        ))}
        {CITY.wins.map(([wx, wy], i) => <rect key={i} className="win" x={wx} y={wy} width="3.2" height="4.5" rx=".6" />)}
      </svg>
      <div className="sky__scrim" />
    </div>
  );
}

/** Gradients the icons and sparklines paint with (url(#g-sun) …). Once, in the shell. */
export function SvgDefs() {
  return (
    <svg width="0" height="0" className="visually-hidden" aria-hidden="true" focusable="false">
      <defs>
        <linearGradient id="g-sun" x1="0" y1="0" x2="0" y2="1" gradientUnits="objectBoundingBox"><stop offset="0" stopColor="#ffc861" /><stop offset=".55" stopColor="#ff7a59" /><stop offset="1" stopColor="#ff3d7f" /></linearGradient>
        <linearGradient id="g-sun-h" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stopColor="#ffc861" /><stop offset=".5" stopColor="#ff7a59" /><stop offset="1" stopColor="#ff3d7f" /></linearGradient>
        <linearGradient id="g-area" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stopColor="#ff7a59" stopOpacity=".35" /><stop offset="1" stopColor="#ff7a59" stopOpacity="0" /></linearGradient>
      </defs>
    </svg>
  );
}

/* ---------- cabeceras y pestañas ---------- */

export interface TabDef { id: string; label: string; icon: IconName; href: string; badge?: string }

// Inside a section with a PageBand the band carries the h1: a page's own PageHead becomes the
// heading of its tab (an h2 for screen readers, the line and the actions on view).
const BandContext = createContext(false);
export const InBand = BandContext.Provider;

/** The strip of sky at the top of an inner section: its title, a line, and its tabs. */
export function PageBand({ title, line, tabs, current, label, onTabKey }: {
  title: string; line?: ReactNode; tabs?: TabDef[]; current?: string; label?: string; onTabKey?: () => void;
}) {
  return (
    <header className="sky band">
      <Sky />
      <div className="band__text">
        <h1 tabIndex={-1}>{title}</h1>
        {line ? <p>{line}</p> : null}
      </div>
      {tabs && tabs.length > 1 ? <Tabs tabs={tabs} current={current ?? tabs[0].id} label={label ?? title} onKey={onTabKey} /> : null}
    </header>
  );
}

/** Tabs are links (#section/tab), so the back button and every old link work. Arrows, Home and End move between them. */
export function Tabs({ tabs, current, label, onKey }: { tabs: TabDef[]; current: string; label: string; onKey?: () => void }) {
  const ref = useRef<HTMLElement>(null);
  const keys = (e: KeyboardEvent) => {
    const i = tabs.findIndex((x) => x.id === current);
    const n = e.key === "ArrowRight" ? i + 1 : e.key === "ArrowLeft" ? i - 1 : e.key === "Home" ? 0 : e.key === "End" ? tabs.length - 1 : null;
    if (n === null) return;
    e.preventDefault();
    const next = tabs[(n + tabs.length) % tabs.length];
    onKey?.();
    window.location.hash = next.href.slice(1);
    window.requestAnimationFrame(() => ref.current?.querySelector<HTMLElement>(`[data-tab="${next.id}"]`)?.focus());
  };
  return (
    <nav className="tabs" role="tablist" aria-label={label} ref={ref} onKeyDown={keys}>
      {tabs.map((x) => {
        const on = x.id === current;
        return (
          <a key={x.id} className="tab" role="tab" id={`tab-${x.id}`} data-tab={x.id} href={x.href} aria-selected={on} aria-controls={on ? "tabpanel" : undefined}
            tabIndex={on ? 0 : -1} onClick={() => onKey?.()}>
            <Icon name={x.icon} />{x.label}{x.badge ? <span className="pill">{x.badge}</span> : null}
          </a>
        );
      })}
    </nav>
  );
}

export function PageHead({ title, line, actions }: { title: string; line?: ReactNode; actions?: ReactNode }) {
  const inBand = useContext(BandContext);
  if (inBand) {
    return (
      <div className="page-sub">
        <h2 className="visually-hidden">{title}</h2>
        {line ? <p className="lead">{line}</p> : null}
        {actions ? <div className="page-sub__actions">{actions}</div> : null}
      </div>
    );
  }
  return <PageBand title={title} line={line} />;
}

/* ---------- piezas ---------- */

export function Card({ title, icon, pill, children, foot, className, id }: {
  title: ReactNode; icon?: IconName; pill?: ReactNode; children?: ReactNode; foot?: ReactNode; className?: string; id?: string;
}) {
  const auto = useId();
  const hid = id ?? auto;
  return (
    <section className={"card" + (className ? " " + className : "")} aria-labelledby={hid}>
      <div className="card__head">
        {icon ? <span className="card__icon"><Icon name={icon} /></span> : null}
        <h2 id={hid}>{title}</h2>
        {pill}
      </div>
      {children}
      {foot ? <div className="card__foot">{foot}</div> : null}
    </section>
  );
}

/** A way to play: a big card that is one button (or one link). */
export function WayCard({ icon, tone, title, line, onClick, href, busy, disabled }: {
  icon: IconName; tone?: "sun" | "violet" | "sea"; title: string; line: string; onClick?: () => void; href?: string; busy?: boolean; disabled?: boolean;
}) {
  const inner = (
    <>
      <span className={"way__icon" + (tone && tone !== "sun" ? ` way__icon--${tone}` : "")}>{busy ? <span className="spinner keep-motion" aria-hidden="true" /> : <Icon name={icon} />}</span>
      <span><span className="way__title">{title}</span><span className="way__line">{line}</span></span>
      <span className="way__go"><Icon name="chev" size="sm" /></span>
    </>
  );
  if (href) return <a className="way" href={href}>{inner}</a>;
  return (
    <button type="button" className="way" onClick={busy ? undefined : onClick} disabled={disabled && !busy} aria-disabled={busy || undefined} aria-busy={busy || undefined}>
      {inner}
    </button>
  );
}

export function Stepper({ steps, current, label }: { steps: string[]; current: number; label?: string }) {
  return (
    <ol className="stepper" aria-label={label ?? t("Pasos")}>
      {steps.map((s, i) => (
        <li key={s} className={i < current ? "is-done" : i === current ? "is-on" : undefined} aria-current={i === current ? "step" : undefined}>{s}</li>
      ))}
    </ol>
  );
}

export interface PickItem { value: string; name: string; meta?: string; tag?: ReactNode; disabled?: boolean }

/** A list of choices as big rows, one of them chosen (radio buttons underneath). */
export function PickList({ name, legend, items, value, onChange, disabled }: {
  name: string; legend: string; items: PickItem[]; value: string; onChange: (v: string) => void; disabled?: boolean;
}) {
  return (
    <fieldset className="picks" disabled={disabled}>
      <legend className="visually-hidden">{legend}</legend>
      {items.map((it) => (
        <label key={it.value} className="pick">
          <input type="radio" name={name} value={it.value} checked={it.value === value} disabled={it.disabled} onChange={() => onChange(it.value)} />
          <span className="pick__radio" aria-hidden="true" />
          <span><span className="pick__name">{it.name}</span>{it.meta ? <span className="pick__meta">{it.meta}</span> : null}</span>
          {it.tag ?? <span />}
        </label>
      ))}
    </fieldset>
  );
}

/** What is about to happen, in one sentence, with its buttons: stays at the bottom while scrolling. */
export function ActionBar({ children, actions }: { children: ReactNode; actions: ReactNode }) {
  return (
    <div className="actionbar">
      <p>{children}</p>
      {actions}
    </div>
  );
}

export function StatusChip({ tone = "idle", children, href, onClick }: { tone?: "idle" | "live" | "update"; children: ReactNode; href?: string; onClick?: () => void }) {
  if (href) return <a className={`chip chip--${tone}`} href={href}>{children}</a>;
  if (onClick) return <button type="button" className={`chip chip--${tone}`} onClick={onClick}>{children}</button>;
  return <span className={`chip chip--${tone}`} role="status">{children}</span>;
}

/** A small line of values (fps over a game). Decorative: the number next to it says what matters. */
export function Sparkline({ values, className = "spark" }: { values: number[]; className?: string }) {
  const v = values.filter((x) => Number.isFinite(x));
  if (v.length < 2) return null;
  const max = Math.max(...v), min = Math.min(...v);
  const span = max - min || 1;
  const pts = v.map((y, i) => [(i / (v.length - 1)) * 180, 36 - ((y - min) / span) * 30]);
  const line = pts.map(([x, y], i) => `${i ? "L" : "M"}${x.toFixed(1)} ${y.toFixed(1)}`).join(" ");
  return (
    <svg className={className} viewBox="0 0 180 40" preserveAspectRatio="none" aria-hidden="true" focusable="false">
      <path className="area" d={`M0 40 L${line.slice(1)} L180 40Z`} />
      <path className="line" d={line} />
    </svg>
  );
}

/** A «⋯» button with a short list of less common actions. Esc or a click outside closes it. */
export function MoreMenu({ label, items }: { label: string; items: { label: string; onClick: () => void; disabled?: boolean; danger?: boolean }[] }) {
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const id = useId();
  useEffect(() => {
    if (!open) return;
    const away = (e: MouseEvent) => { if (!box.current?.contains(e.target as Node)) setOpen(false); };
    document.addEventListener("mousedown", away);
    box.current?.querySelector<HTMLElement>(".menu__item:not(:disabled)")?.focus();
    return () => document.removeEventListener("mousedown", away);
  }, [open]);
  const keys = (e: KeyboardEvent) => {
    if (e.key === "Escape" && open) { e.stopPropagation(); setOpen(false); box.current?.querySelector<HTMLElement>(".menu__btn")?.focus(); return; }
    if (!open || (e.key !== "ArrowDown" && e.key !== "ArrowUp")) return;
    e.preventDefault();
    const list = Array.from(box.current?.querySelectorAll<HTMLElement>(".menu__item:not(:disabled)") ?? []);
    const i = list.indexOf(document.activeElement as HTMLElement);
    list[(i + (e.key === "ArrowDown" ? 1 : -1) + list.length) % list.length]?.focus();
  };
  return (
    <div className="menu" ref={box} onKeyDown={keys}>
      <button type="button" className="btn btn--secondary menu__btn" aria-label={label} aria-haspopup="menu" aria-expanded={open} aria-controls={id} onClick={() => setOpen((o) => !o)}>
        <Icon name="mas" />
      </button>
      <div className="menu__list" role="menu" id={id} hidden={!open}>
        {items.map((it) => (
          <button key={it.label} type="button" role="menuitem" className={"menu__item" + (it.danger ? " menu__item--danger" : "")} disabled={it.disabled}
            onClick={() => { setOpen(false); it.onClick(); }}>{it.label}</button>
        ))}
      </div>
    </div>
  );
}

/** A page that breaks shows what broke and the way back, instead of a blank window. */
export class Boundary extends Component<{ children: ReactNode; reset?: unknown }, { err: string | null; reset?: unknown }> {
  state: { err: string | null; reset?: unknown } = { err: null, reset: undefined };
  static getDerivedStateFromError(e: unknown) { return { err: e instanceof Error ? e.message : String(e) }; }
  static getDerivedStateFromProps(p: { reset?: unknown }, s: { err: string | null; reset?: unknown }) {
    return p.reset !== s.reset ? { err: null, reset: p.reset } : null;
  }
  render() {
    if (!this.state.err) return this.props.children;
    return (
      <div className="boundary">
        <Notice tone="error">{t("Esta parte de Ocaso ha fallado: {err}", { err: this.state.err })}</Notice>
        <a className="btn btn--secondary" href="#inicio"><span>{t("volver a inicio")}</span></a>
      </div>
    );
  }
}

/** Loads data with loading, error and empty states handled by the caller's render. */
export function useLoad<T>(fn: () => Promise<T>, deps: unknown[] = []) {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [tick, setTick] = useState(0);
  useEffect(() => {
    let live = true;
    setLoading(true);
    fn()
      .then((d) => { if (live) { setData(d); setError(null); } })
      .catch((e) => { if (live) setError(typeof e === "string" ? e : String(e)); })
      .finally(() => { if (live) setLoading(false); });
    return () => { live = false; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [...deps, tick]);
  return { data, error, loading, reload: () => setTick((t) => t + 1), setData };
}

export function Readout({ label, value, live }: { label: string; value: ReactNode; live?: boolean }) {
  return (
    <div className="readout">
      <dt>{label}</dt>
      <dd className={live ? "is-live" : undefined}>{value}</dd>
    </div>
  );
}
