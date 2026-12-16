import { ReactNode, useEffect, useState } from "react";
import { valueLabel } from "./labels";
import { t } from "./i18n";

export function Field({ label, hint, children, htmlFor }: { label: string; hint?: ReactNode; children: ReactNode; htmlFor?: string }) {
  return (
    <div className="field">
      <label className="field__label" htmlFor={htmlFor}>{label}</label>
      {children}
      <p className="field__hint">{hint ?? " "}</p>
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
  children, onClick, kind = "secondary", disabled, busy, type = "button", title, big, expanded,
}: {
  children: ReactNode; onClick?: () => void; kind?: "primary" | "secondary" | "quiet" | "danger"; disabled?: boolean;
  busy?: boolean; type?: "button" | "submit"; title?: string; big?: boolean; expanded?: boolean;
}) {
  // While busy the button stays focusable (aria-disabled, clicks ignored), even if the page also
  // disables it: a disabled button drops the focus to the page, and keyboard and pad players
  // would start over from the top.
  return (
    <button type={type} className={`btn btn--${kind}${big ? " btn--big" : ""}`} disabled={disabled && !busy}
      onClick={(e) => { if (busy) { e.preventDefault(); return; } onClick?.(); }}
      aria-disabled={busy || undefined} aria-busy={busy || undefined} aria-expanded={expanded} title={title}>
      {busy ? <span className="spinner keep-motion" aria-hidden="true" /> : null}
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

export function PageHead({ title, line, actions }: { title: string; line?: ReactNode; actions?: ReactNode }) {
  return (
    <header className="page-head">
      <div className="page-head__text">
        <h1 tabIndex={-1}>{title}</h1>
        {line ? <p className="lead">{line}</p> : null}
      </div>
      {actions ? <div className="page-head__actions">{actions}</div> : null}
    </header>
  );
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
