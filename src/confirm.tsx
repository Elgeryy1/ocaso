import { useEffect, useRef, useState } from "react";
import { Button } from "./ui";
import { t } from "./i18n";

// Yes / no questions inside Ocaso's own window. The system ones (window.confirm, the dialog
// plugin's ask) take the focus away from the window and gamepad.ts stops reading the pad, so in
// console mode nobody could answer them. Same call as the plugin's ask; <ConfirmHost /> in App
// shows the questions one after another.

export interface AskOptions { title?: string; kind?: "info" | "warning" | "error"; okLabel?: string; cancelLabel?: string }
interface Pending { id: number; message: string; opts: AskOptions; done: (ok: boolean) => void }

let push: ((p: Pending) => void) | null = null;
let nextId = 1;

export function ask(message: string, opts: AskOptions = {}): Promise<boolean> {
  return new Promise((resolve) => {
    if (push) push({ id: nextId++, message, opts, done: resolve });
    else resolve(window.confirm(opts.title ? `${opts.title}\n\n${message}` : message));
  });
}

export function ConfirmHost() {
  const [queue, setQueue] = useState<Pending[]>([]);
  const ref = useRef<HTMLDialogElement>(null);
  const actions = useRef<HTMLDivElement>(null);
  const pending = useRef<Pending[]>([]);
  pending.current = queue;
  const cur = queue[0];

  useEffect(() => {
    push = (p) => setQueue((q) => [...q, p]);
    return () => {
      push = null;
      // Unmounted with questions waiting: they count as "no".
      for (const p of pending.current) p.done(false);
    };
  }, []);

  useEffect(() => {
    const d = ref.current;
    if (!d) return;
    if (cur && !d.open) d.showModal();
    if (!cur && d.open) d.close();
    if (!cur) return;
    // A warning starts on "cancel", so a double press never confirms it.
    const btns = actions.current?.querySelectorAll<HTMLButtonElement>("button");
    if (btns?.length) (cur.opts.kind === "warning" ? btns[btns.length - 1] : btns[0]).focus();
  }, [cur]);

  const answer = (id: number, ok: boolean) => {
    const p = pending.current.find((x) => x.id === id);
    if (!p) return;
    p.done(ok);
    setQueue((q) => q.filter((x) => x.id !== id));
  };

  const warn = cur?.opts.kind === "warning" || cur?.opts.kind === "error";
  return (
    <dialog ref={ref} className="ask" aria-labelledby={cur?.opts.title ? "confirm-h" : "confirm-msg"}
      onCancel={(e) => { e.preventDefault(); if (cur) answer(cur.id, false); }}
      onClose={() => { if (cur) answer(cur.id, false); }}>
      {cur ? (
        <>
          {cur.opts.title ? <h2 id="confirm-h">{cur.opts.title}</h2> : null}
          <div id="confirm-msg" className="ask__msg">
            {cur.message.split(/\n{2,}/).map((para, i) => <p key={i}>{para}</p>)}
          </div>
          <div className="row" ref={actions} key={cur.id}>
            <Button kind={warn ? "danger" : "primary"} onClick={() => answer(cur.id, true)}>{cur.opts.okLabel ?? t("aceptar")}</Button>
            <Button kind="quiet" onClick={() => answer(cur.id, false)}>{cur.opts.cancelLabel ?? t("cancelar")}</Button>
          </div>
        </>
      ) : null}
    </dialog>
  );
}
