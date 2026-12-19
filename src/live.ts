import { useEffect, useState } from "react";
import { api, LogReport } from "./api";

// What the game says while it runs (fps, graphics card, memory), read from its log every 3 seconds
// by one poller shared by the top bar and inicio. Paused while Ocaso is hidden (minimised, behind
// the game): nobody is looking. The last minutes of fps are kept for the sparkline.

export interface Live { report: LogReport | null; fps: number[] }

let current: Live = { report: null, fps: [] };
let users = 0;
let timer = 0;
const listeners = new Set<(l: Live) => void>();

function poll() {
  if (document.hidden) return;
  api.perfReport(true).then((r) => {
    const last = r.samples[r.samples.length - 1];
    const fps = last && last.t !== current.report?.samples[current.report.samples.length - 1]?.t ? [...current.fps, last.fps].slice(-40) : current.fps;
    current = { report: r, fps };
    listeners.forEach((f) => f(current));
  }).catch(() => undefined);
}

function start() {
  poll();
  timer = window.setInterval(poll, 3000);
  document.addEventListener("visibilitychange", poll);
}

function stop() {
  window.clearInterval(timer);
  document.removeEventListener("visibilitychange", poll);
  current = { report: null, fps: [] };
}

/** The live readings while `running`; null report until the first answer, and after the game closes. */
export function useLive(running: boolean): Live {
  const [live, setLive] = useState<Live>(running ? current : { report: null, fps: [] });
  useEffect(() => {
    if (!running) { setLive({ report: null, fps: [] }); return; }
    listeners.add(setLive);
    if (users++ === 0) start();
    else setLive(current);
    return () => {
      listeners.delete(setLive);
      if (--users === 0) stop();
    };
  }, [running]);
  return live;
}
