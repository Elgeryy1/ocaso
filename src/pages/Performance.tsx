import { useEffect, useRef, useState } from "react";
import { ask } from "@tauri-apps/plugin-dialog";
import { api, PROFILE_LABEL, errText, fmt1, fmtInt, fmtStamp, Hardware, HeavyProcess, LogReport, Sample, SessionRecord } from "../api";
import { Button, Notice, PageHead, Readout, Skeleton, useLoad } from "../ui";
import { BenchSection } from "./Benchmark";

function FpsChart({ samples, cap }: { samples: Sample[]; cap: number }) {
  const [hover, setHover] = useState<number | null>(null);
  const ref = useRef<SVGSVGElement>(null);
  const W = 960, H = 260, L = 44, R = 16, T = 16, B = 32;
  const max = Math.max(cap, ...samples.map((s) => s.fps)) * 1.08;
  const x = (i: number) => L + (samples.length <= 1 ? 0 : (i / (samples.length - 1)) * (W - L - R));
  const y = (v: number) => T + (1 - v / max) * (H - T - B);
  const d = samples.map((s, i) => `${i ? "L" : "M"}${x(i).toFixed(1)},${y(s.fps).toFixed(1)}`).join(" ");
  const ticks = [0, Math.round(max / 2 / 10) * 10, cap].filter((v, i, a) => a.indexOf(v) === i);
  const time = (t: string) => t.slice(11, 19);

  function onMove(e: React.PointerEvent<SVGSVGElement>) {
    const box = ref.current?.getBoundingClientRect();
    if (!box || samples.length === 0) return;
    const px = ((e.clientX - box.left) / box.width) * W;
    const i = Math.round(((px - L) / (W - L - R)) * (samples.length - 1));
    setHover(Math.min(samples.length - 1, Math.max(0, i)));
  }
  const h = hover !== null ? samples[hover] : null;

  return (
    <figure className="chart well blueprint">
      <svg ref={ref} viewBox={`0 0 ${W} ${H}`} role="img"
        aria-label={`Fps del juego en la última sesión: ${samples.length} muestras cada 5 segundos, límite de ${cap}.`}
        onPointerMove={onMove} onPointerLeave={() => setHover(null)}>
        {ticks.map((t) => (
          <g key={t} className="chart__tick">
            <line x1={L} x2={W - R} y1={y(t)} y2={y(t)} />
            <text x={L - 8} y={y(t)} dy="0.32em" textAnchor="end">{t}</text>
          </g>
        ))}
        <line className="chart__cap" x1={L} x2={W - R} y1={y(cap)} y2={y(cap)} />
        <text className="chart__cap-label" x={W - R} y={y(cap) - 6} textAnchor="end">límite {cap} fps</text>
        <path className="chart__line" d={d} />
        {samples.length ? (
          <>
            <text className="chart__axis" x={L} y={H - 8}>{time(samples[0].t)}</text>
            <text className="chart__axis" x={W - R} y={H - 8} textAnchor="end">{time(samples[samples.length - 1].t)}</text>
          </>
        ) : null}
        {h && hover !== null ? (
          <g className="chart__hover">
            <line x1={x(hover)} x2={x(hover)} y1={T} y2={H - B} />
            <circle cx={x(hover)} cy={y(h.fps)} r={5} />
          </g>
        ) : null}
      </svg>
      {h ? (
        <div className="chart__tip" role="status">
          <span className="readout">{time(h.t)}</span>
          <span><strong>{fmt1(h.fps)}</strong> fps del juego</span>
          {h.gpu_busy !== null ? <span>gráfica al {fmtInt(h.gpu_busy)}&nbsp;%</span> : null}
          {h.vram_used ? <span>{fmtInt(h.vram_used)}&nbsp;MB de VRAM</span> : null}
        </div>
      ) : (
        <figcaption>Fps del juego cada 5 segundos, según el log de LarpCity. Pasa el ratón para ver cada muestra.</figcaption>
      )}
    </figure>
  );
}

export function Performance({ running, consoleMode = false }: { running: boolean; consoleMode?: boolean }) {
  const hw = useLoad<Hardware>(() => api.hardware());
  const [log, setLog] = useState<LogReport | null>(null);
  const [logErr, setLogErr] = useState<string | null>(null);
  const procs = useLoad<HeavyProcess[]>(() => api.heavyProcesses());
  const sessions = useLoad<SessionRecord[]>(() => api.sessions());
  const [opts, setOpts] = useState<{ frame_rate: string } | null>(null);
  const [showTable, setShowTable] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);

  useEffect(() => {
    const load = () => api.perfReport().then((r) => { setLog(r); setLogErr(null); }).catch((e) => setLogErr(errText(e)));
    load();
    api.getOptions().then(setOpts).catch(() => undefined);
    if (!running) return;
    const t = window.setInterval(load, 5000);
    return () => window.clearInterval(t);
  }, [running]);

  async function endProc(p: HeavyProcess) {
    const ok = await ask(`Se cierra ${p.name} (proceso ${p.pid}) sin guardar lo que tenga abierto. Úsalo solo si sabes qué es.`, { title: "Cerrar proceso", kind: "warning", okLabel: "cerrar", cancelLabel: "cancelar" });
    if (!ok) return;
    try { await api.endProcess(p.pid); setMsg(`${p.name} cerrado.`); procs.reload(); hw.reload(); } catch (e) { setMsg(errText(e)); }
  }

  const s = log?.summary;
  const pace = log?.pacing.filter((p) => p.median > 0) ?? [];
  const shownFps = pace.length ? 1000 / (pace.map((p) => p.median).sort((a, b) => a - b)[Math.floor(pace.length / 2)]) : null;
  const cap = parseInt(opts?.frame_rate ?? "60") || 60;
  const g = hw.data?.gpus[0];

  return (
    <div className="page">
      <PageHead title="rendimiento" line={running ? "En directo: se actualiza cada 5 segundos mientras juegas." : "Datos de tu equipo y de la última partida, sacados del log de LarpCity."} />

      <section className="group" aria-labelledby="pf-hw">
        <h2 id="pf-hw">tu equipo</h2>
        {hw.loading && !hw.data ? <Skeleton rows={2} /> : null}
        {hw.data ? (
          <dl className="readouts readouts--wide">
            <Readout label="procesador" value={`${hw.data.cpu}, ${hw.data.cores} hilos`} />
            <Readout label="gráfica" value={g ? `${g.name}, ${fmtInt(g.vram_mb)} MB` : "sin GPU NVIDIA detectada"} />
            <Readout label="driver" value={g ? g.driver : "no disponible"} />
            <Readout label="temperatura de la gráfica" value={g && g.temp_c !== null ? `${fmt1(g.temp_c)}\u00a0°C` : "no disponible"} />
            <Readout label="RAM libre" value={`${fmtInt(hw.data.ram_free_mb)} de ${fmtInt(hw.data.ram_mb)} MB`} />
            <Readout label="memoria comprometida" value={`${fmtInt(hw.data.commit_used_mb)} de ${fmtInt(hw.data.commit_limit_mb)} MB`} />
            <Readout label="sistema" value={hw.data.os} />
          </dl>
        ) : null}
        {hw.data && g && g.vram_mb <= 12288 ? (
          <p className="group__line">Con {fmtInt(g.vram_mb)} MB de VRAM, LarpCity recomienda el perfil Series S.</p>
        ) : null}
      </section>

      <section className="group" aria-labelledby="pf-session">
        <div className="group__head">
          <h2 id="pf-session">{running ? "esta partida" : "última partida"}</h2>
          {log?.samples.length ? <Button kind="quiet" onClick={() => setShowTable(!showTable)}>{showTable ? "ver gráfica" : "ver datos"}</Button> : null}
        </div>
        {logErr ? <Notice tone="error">{logErr}</Notice> : null}
        {!log && !logErr ? <Skeleton rows={5} /> : null}
        {log && !log.found ? (
          <div className="empty empty--inline"><h3>aún no hay datos</h3><p>Juega una partida: LarpCity apunta el rendimiento en logs\play.log y aparecerá aquí.</p></div>
        ) : null}
        {log?.found && s ? (
          <>
            <dl className="readouts">
              <Readout label="fps del juego, media" value={s.samples ? fmt1(s.avg_fps) : "sin muestras"} live={running} />
              <Readout label="fps del juego, 5 % peores" value={s.samples ? fmt1(s.low_fps) : "sin muestras"} />
              <Readout label="presentaciones por segundo, mediana" value={shownFps ? fmt1(shownFps) : "sin datos"} />
              <Readout label="uso de la gráfica, media" value={s.avg_gpu_busy !== null ? `${fmtInt(s.avg_gpu_busy)} %` : "sin datos"} />
              <Readout label="VRAM, pico" value={s.peak_vram ? `${fmtInt(s.peak_vram)} de ${fmtInt(s.vram_budget ?? 0)} MB` : "sin datos"} />
              <Readout label="registro" value={log.modified ? fmtStamp(log.modified) : "en curso"} />
            </dl>
            {log.samples.length ? (
              showTable ? (
                <div className="table-scroll">
                  <table className="table">
                    <thead><tr><th scope="col">Hora</th><th scope="col" className="num">Fps del juego</th><th scope="col" className="num">Ms por frame</th><th scope="col" className="num">Gráfica (%)</th><th scope="col" className="num">VRAM (MB)</th></tr></thead>
                    <tbody>
                      {log.samples.map((x) => (
                        <tr key={x.t}><th scope="row" className="num">{x.t.slice(11, 19)}</th><td className="num">{fmt1(x.fps)}</td><td className="num">{fmt1(x.ms)}</td><td className="num">{x.gpu_busy !== null ? fmtInt(x.gpu_busy) : ""}</td><td className="num">{x.vram_used ? fmtInt(x.vram_used) : ""}</td></tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              ) : (
                <FpsChart samples={log.samples} cap={cap} />
              )
            ) : null}
            <p className="group__line">
              Las pantallas de carga salen como caídas cerca de cero y no cuentan en la media. «Presentaciones por segundo» sale del tiempo entre fotogramas presentados que apunta LarpCity; el uso de la gráfica es el porcentaje que mide LarpCity.
            </p>
          </>
        ) : null}
      </section>

      <BenchSection running={running} consoleMode={consoleMode} />

      <section className="group" aria-labelledby="pf-history">
        <h2 id="pf-history">partidas lanzadas desde aquí</h2>
        {sessions.data && sessions.data.length === 0 ? <p className="muted">Todavía ninguna: se apuntan al cerrar el juego.</p> : null}
        {sessions.data && sessions.data.length > 0 ? (
          <table className="table">
            <thead><tr><th scope="col">Inicio</th><th scope="col">Perfil</th><th scope="col" className="num">Minutos</th><th scope="col" className="num">Fps del juego</th><th scope="col" className="num">5 % peores</th><th scope="col" className="num">Avisos</th></tr></thead>
            <tbody>
              {[...sessions.data].reverse().map((r) => (
                <tr key={r.started + r.profile}>
                  <th scope="row" className="num">{r.started}</th>
                  <td>{PROFILE_LABEL[r.profile] ?? "historia"}, Series {r.console.toUpperCase()}</td>
                  <td className="num">{fmt1(r.minutes)}</td>
                  <td className="num">{fmt1(r.avg_fps)}</td>
                  <td className="num">{fmt1(r.low_fps)}</td>
                  <td className="num">{r.warnings}</td>
                </tr>
              ))}
            </tbody>
          </table>
        ) : null}
      </section>

      <section className="group" aria-labelledby="pf-procs">
        <div className="group__head">
          <h2 id="pf-procs">lo que más memoria usa ahora</h2>
          <Button kind="quiet" onClick={() => { procs.reload(); hw.reload(); }}>actualizar</Button>
        </div>
        {msg ? <Notice tone="info">{msg}</Notice> : null}
        {procs.loading && !procs.data ? <Skeleton rows={4} /> : null}
        {procs.data ? (
          <table className="table">
            <thead><tr><th scope="col">Programa</th><th scope="col" className="num">Memoria</th><th scope="col"><span className="visually-hidden">Acciones</span></th></tr></thead>
            <tbody>
              {procs.data.map((p) => (
                <tr key={p.pid}>
                  <th scope="row"><span className="action__name">{p.name}</span><span className="action__hint">proceso {p.pid}</span></th>
                  <td className="num">{fmtInt(p.mb)}&nbsp;MB</td>
                  <td className="cell-actions">{p.closable ? <Button kind="quiet" onClick={() => endProc(p)}>cerrar</Button> : <span className="muted">del sistema</span>}</td>
                </tr>
              ))}
            </tbody>
          </table>
        ) : null}
      </section>
    </div>
  );
}
