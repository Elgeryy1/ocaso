// Controller navigation for the whole launcher (standard mapping, Xbox layout):
// D-pad or left stick move focus to the nearest control in that direction, A activates,
// B goes back (closes a dialog, else returns to inicio), LB / RB step through the sections,
// LT / RT through the tabs of a section, Start opens the power menu, the right stick scrolls. Inside a select, left and right
// change its value. Polling stops while the window is not focused, so the game gets the pad.

type Dir = "up" | "down" | "left" | "right";

const FOCUSABLE =
  'a[href], button:not([disabled]), input:not([disabled]):not([type="hidden"]), select:not([disabled]), textarea:not([disabled]), summary, [tabindex]:not([tabindex="-1"])';

export interface PadHandlers {
  back: () => void;
  start: () => void;
  section: (step: -1 | 1) => void;
  tab: (step: -1 | 1) => void;
}

function visible(el: HTMLElement): boolean {
  const r = el.getBoundingClientRect();
  if (r.width === 0 && r.height === 0) return false;
  const st = getComputedStyle(el);
  return st.visibility !== "hidden" && st.display !== "none";
}

function scope(): ParentNode {
  // An open modal dialog keeps focus inside it.
  const dlg = document.querySelector<HTMLDialogElement>("dialog[open]");
  return dlg ?? document;
}

function candidates(): HTMLElement[] {
  return Array.from(scope().querySelectorAll<HTMLElement>(FOCUSABLE)).filter((el) => visible(el) && !el.closest("[inert]"));
}

const smooth = (): ScrollBehavior => (matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth");

function center(r: DOMRect) {
  return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
}

export function moveFocus(dir: Dir) {
  const list = candidates();
  if (!list.length) return;
  const cur = document.activeElement as HTMLElement | null;
  if (!cur || cur === document.body || !scope().contains(cur)) {
    (list.find((el) => el.closest("main")) ?? list[0]).focus();
    return;
  }
  const a = cur.getBoundingClientRect();
  const ca = center(a);
  let best: HTMLElement | null = null;
  let bestScore = Infinity;
  for (const el of list) {
    if (el === cur) continue;
    const b = el.getBoundingClientRect();
    const cb = center(b);
    const dx = cb.x - ca.x;
    const dy = cb.y - ca.y;
    // Must lie in the half-plane of the direction, past the current element's edge.
    const ok =
      dir === "up" ? b.bottom <= a.top + 4 :
      dir === "down" ? b.top >= a.bottom - 4 :
      dir === "left" ? b.right <= a.left + 4 :
      b.left >= a.right - 4;
    if (!ok) continue;
    const vertical = dir === "up" || dir === "down";
    // Sideways moves stay on the same row: something must share some height with the current control.
    const overlap = vertical ? Math.min(a.right, b.right) - Math.max(a.left, b.left) : Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
    if (!vertical && overlap <= 0) continue;
    const main = vertical ? Math.abs(dy) : Math.abs(dx);
    const cross = vertical ? Math.abs(dx) : Math.abs(dy);
    const score = main + cross * 2.5 - (overlap > 0 ? 40 : 0);
    if (score < bestScore) {
      bestScore = score;
      best = el;
    }
  }
  if (best) {
    best.focus({ preventScroll: true });
    best.scrollIntoView({ block: "nearest", inline: "nearest", behavior: smooth() });
  } else if (dir === "up" || dir === "down") {
    window.scrollBy({ top: dir === "up" ? -240 : 240, behavior: smooth() });
  }
}

function stepSelect(el: HTMLSelectElement, step: number): boolean {
  const opts = Array.from(el.options).filter((o) => !o.disabled);
  const i = opts.findIndex((o) => o.value === el.value);
  const next = opts[Math.max(0, Math.min(opts.length - 1, i + step))];
  if (!next || next.value === el.value) return false;
  const setter = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value")?.set;
  setter?.call(el, next.value);
  el.dispatchEvent(new Event("change", { bubbles: true }));
  return true;
}

function activate() {
  const el = document.activeElement as HTMLElement | null;
  // Never press something behind an open dialog: bring focus into it first.
  if (!el || el === document.body || !scope().contains(el)) {
    candidates()[0]?.focus();
    return;
  }
  if (el instanceof HTMLInputElement && (el.type === "text" || el.type === "search" || el.type === "number" || !el.type)) {
    el.select();
    return;
  }
  el.click();
}

// Buttons of the standard mapping.
const A = 0, B = 1, LB = 4, RB = 5, LT = 6, RT = 7, START = 9, UP = 12, DOWN = 13, LEFT = 14, RIGHT = 15;

export function startGamepad(h: PadHandlers): () => void {
  let raf = 0;
  const held = new Map<string, number>(); // key -> time of next repeat
  let active = false;
  let blurred = false;

  const press = (key: string, now: number, fire: () => void) => {
    const next = held.get(key);
    if (next === undefined) {
      fire();
      held.set(key, now + 380);
    } else if (now >= next) {
      fire();
      held.set(key, now + 110);
    }
  };

  const loop = (now: number) => {
    raf = requestAnimationFrame(loop);
    if (!document.hasFocus()) {
      blurred = true;
      return;
    }
    const pads = navigator.getGamepads ? navigator.getGamepads() : [];
    const down = new Set<string>();
    for (const p of pads) {
      if (!p || p.mapping !== "standard") continue;
      const b = (i: number) => !!p.buttons[i]?.pressed;
      const ax = p.axes[0] ?? 0, ay = p.axes[1] ?? 0, ry = p.axes[3] ?? 0;
      if (b(UP) || ay < -0.6) down.add("up");
      if (b(DOWN) || ay > 0.6) down.add("down");
      if (b(LEFT) || ax < -0.6) down.add("left");
      if (b(RIGHT) || ax > 0.6) down.add("right");
      if (b(A)) down.add("a");
      if (b(B)) down.add("b");
      if (b(LB)) down.add("lb");
      if (b(RB)) down.add("rb");
      // The triggers are analog: half way down counts as a press.
      if ((p.buttons[LT]?.value ?? 0) > 0.5) down.add("lt");
      if ((p.buttons[RT]?.value ?? 0) > 0.5) down.add("rt");
      if (b(START)) down.add("start");
      if (Math.abs(ry) > 0.3) window.scrollBy({ top: ry * 22 });
    }
    if (down.size && !active) {
      active = true;
      document.documentElement.classList.add("pad-active");
    }
    if (blurred) {
      // Back from the game: whatever is still held (the A that quit it) counts only after release.
      blurred = false;
      held.clear();
      for (const key of down) held.set(key, Infinity);
    }
    for (const key of Array.from(held.keys())) if (!down.has(key)) held.delete(key);
    for (const key of down) {
      const el = document.activeElement;
      if ((key === "left" || key === "right") && el instanceof HTMLSelectElement) {
        press(key, now, () => { if (!stepSelect(el, key === "left" ? -1 : 1)) moveFocus(key); });
        continue;
      }
      if (key === "up" || key === "down" || key === "left" || key === "right") press(key, now, () => moveFocus(key));
      else if (!held.has(key)) {
        held.set(key, Infinity); // no auto-repeat for actions
        if (key === "a") activate();
        else if (key === "b") {
          const dlg = document.querySelector<HTMLDialogElement>("dialog[open]");
          // Same as Escape: a "cancel" first, so a dialog waiting for an answer hears "no".
          if (dlg) { if (dlg.dispatchEvent(new Event("cancel", { cancelable: true }))) dlg.close(); }
          else h.back();
        } else if (document.querySelector("dialog[open]")) {
          // LB, RB, LT, RT and Start do nothing while a dialog is open.
        } else if (key === "lb") h.section(-1);
        else if (key === "rb") h.section(1);
        else if (key === "lt") h.tab(-1);
        else if (key === "rt") h.tab(1);
        else if (key === "start") h.start();
      }
    }
  };
  raf = requestAnimationFrame(loop);
  const onMouse = () => {
    if (active) {
      active = false;
      document.documentElement.classList.remove("pad-active");
    }
  };
  window.addEventListener("mousemove", onMouse);
  return () => {
    cancelAnimationFrame(raf);
    window.removeEventListener("mousemove", onMouse);
    document.documentElement.classList.remove("pad-active");
  };
}
