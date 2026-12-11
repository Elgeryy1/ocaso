import { useEffect, useState } from "react";
import { ask } from "@tauri-apps/plugin-dialog";
import { api, BenchResult, BenchStatus, errText, fmt1, fmtInt } from "../api";
import { t } from "../i18n";
import { Button, Field, Notice, Select } from "../ui";

type Metric = { key: keyof BenchResult; label: string; unit: string; better: "up" | "down" | "none"; digits?: 0 | 1 };
const METRICS: Metric[] = [
  { key: "avg_fps", label: t("FPS medios"), unit: "fps", better: "up", digits: 1 },
  { key: "low1_fps", label: t("1 % lows"), unit: "fps", better: "up", digits: 1 },
  { key: "low01_fps", label: t("0,1 % lows"), unit: "fps", better: "up", digits: 1 },
  { key: "ft_p50", label: t("frametime mediano"), unit: "ms", better: "down", digits: 1 },
  { key: "ft_p99", label: t("frametime percentil 99"), unit: "ms", better: "down", digits: 1 },
  { key: "ft_max", label: t("peor frametime"), unit: "ms", better: "down", digits: 1 },
  { key: "ram_used_avg_mb", label: t("RAM usada del sistema, media"), unit: "MB", better: "down" },
  { key: "game_ram_max_mb", label: t("RAM del juego, máxima"), unit: "MB", better: "down" },
  { key: "vram_max_mb", label: t("VRAM, máxima"), unit: "MB", better: "down" },
  { key: "gpu_util_avg", label: t("uso de la gráfica, medio"), unit: "%", better: "none" },
  { key: "gpu_temp_max", label: t("temperatura de la gráfica, máxima"), unit: "°C", better: "down" },
  { key: "cpu_temp_max", label: t("temperatura del procesador, máxima (aprox.)"), unit: "°C", better: "down" },
];

const fmtVal = (v: unknown, m: Metric) => (typeof v === "number" ? `${m.digits ? fmt1(v) : fmtInt(v)} ${m.unit}` : t("sin dato"));

export function BenchSection({ running, consoleMode }: { running: boolean; consoleMode: boolean }) {
  const [list, setList] = useState<BenchResult[]>([]);
  const [status, setStatus] = useState<BenchStatus | null>(null);
  const [label, setLabel] = useState(consoleMode ? t("modo consola") : t("sesión normal"));
  const [seconds, setSeconds] = useState("90");
  const [a, setA] = useState("");
  const [b, setB] = useState("");
  const [err, setErr] = useState<string | null>(null);

  const reload = () => api.benchList().then((l) => {
    setList(l);
    const normal = l.find((x) => x.mode === "normal");
    const cons = l.find((x) => x.mode === "consola");
    const keep = (cur: string) => (l.some((x) => x.file === cur) ? cur : "");
    setA((cur) => keep(cur) || normal?.file || l[1]?.file || "");
    setB((cur) => keep(cur) || cons?.file || l[0]?.file || "");
  }).catch(() => setList([]));

  useEffect(() => { reload(); }, []);
  useEffect(() => {
    const t = window.setInterval(() => api.benchStatus().then((s) => {
      setStatus((prev) => {
        if (prev?.running && !s.running) reload();
        return s;
      });
    }).catch(() => undefined), 1000);
    return () => window.clearInterval(t);
  }, []);

  async function start() {
    setErr(null);
    try { await api.benchStart(label, Number(seconds)); setStatus(await api.benchStatus()); } catch (e) { setErr(t(errText(e))); }
  }

  const ra = list.find((x) => x.file === a);
  const rb = list.find((x) => x.file === b);
  const name = (r: BenchResult) => `${r.port ? r.port + ", " : ""}${r.label || r.mode}, ${r.created}`;
  // The newest result of each port (the list comes newest first), ranked by 1 % lows, then average.
  const perPort = list.filter((r, i) => r.port && typeof r.avg_fps === "number" && list.findIndex((x) => x.port === r.port) === i)
    .sort((x, y) => (y.low1_fps ?? 0) - (x.low1_fps ?? 0) || (y.avg_fps ?? 0) - (x.avg_fps ?? 0));

  return (
    <section className="group" aria-labelledby="pf-bench">
      <h2 id="pf-bench" tabIndex={-1}>{t("benchmark")}</h2>
      <p className="group__line">
        {t("Mide un tramo de juego en el port que tengas abierto (LarpCity, VODKA, Darner o ReVIctory): FPS, 1 % y 0,1 % lows y frametimes (con PresentMon, o con el log de larp si tu cuenta aún no tiene permiso para medir fotogramas), RAM, VRAM y temperaturas.")}
        {" "}
        {t("Para comparar, repite el mismo recorrido a la misma hora del juego en sesión normal y en modo consola; en consola, mejor a partir de la segunda partida.")}
      </p>
      <div className="inline-form">
        <Field label={t("Nombre")} htmlFor="bench-label">
          <input id="bench-label" className="input" value={label} maxLength={60} onChange={(e) => setLabel(e.target.value)} />
        </Field>
        <Field label={t("Duración")} htmlFor="bench-secs">
          <Select id="bench-secs" value={seconds} options={["60", "90", "120", "180"]} labels={(v) => t("{n} segundos", { n: v })} onChange={setSeconds} />
        </Field>
        <Button kind="primary" onClick={start} disabled={!!status?.running} busy={!!status?.running}>{t("grabar benchmark")}</Button>
      </div>
      {!running ? <p className="field__hint">{t("Abre el juego (con LarpCity, VODKA, Darner o ReVIctory) y ponte en el punto de partida: el benchmark se lanza con el juego en marcha.")}</p> : null}
      {status?.running ? (
        <p className="field__hint">{t("Midiendo «{label}»: {elapsed} de {total} s. Juega el recorrido sin cambiar ajustes.", { label: status.label, elapsed: status.elapsed, total: status.total })}</p>
      ) : null}
      {status?.error ? <Notice tone="error">{t(status.error)}</Notice> : null}
      {err ? <Notice tone="error">{err}</Notice> : null}
      {status?.last && !status.running ? (
        <Notice tone="ok">{t("Guardado «{label}»: {avg} de media, {low} de 1 % lows.", { label: status.last.label, avg: fmtVal(status.last.avg_fps, METRICS[0]), low: fmtVal(status.last.low1_fps, METRICS[1]) })}</Notice>
      ) : null}

      {perPort.length >= 2 ? (
        <div className="stack">
          <h3>{t("qué port va mejor en tu PC")}</h3>
          <p className="field__hint">{t("El último benchmark de cada port. Para que valga, haz el mismo recorrido en todos con la misma partida (puedes pasarla en «traer partida»).")}</p>
          <table className="table">
            <thead><tr><th scope="col">{t("Port")}</th><th scope="col" className="num">{t("FPS medios")}</th><th scope="col" className="num">{t("1 % lows")}</th><th scope="col" className="num">{t("VRAM máx.")}</th><th scope="col">{t("Medido")}</th></tr></thead>
            <tbody>
              {perPort.map((r, i) => (
                <tr key={r.file}>
                  <th scope="row">{r.port}{i === 0 ? t(", el más fluido") : ""}</th>
                  <td className="num">{fmtVal(r.avg_fps, METRICS[0])}</td>
                  <td className="num">{fmtVal(r.low1_fps, METRICS[1])}</td>
                  <td className="num">{fmtVal(r.vram_max_mb, METRICS[8])}</td>
                  <td>{r.created}, {t(r.frames_source)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : null}

      {list.length >= 2 && ra && rb ? (
        <>
          <div className="inline-form">
            <Field label={t("Comparar")} htmlFor="bench-a">
              <Select id="bench-a" value={a} options={list.map((r) => r.file)} labels={(f) => { const r = list.find((x) => x.file === f); return r ? name(r) : f; }} onChange={setA} />
            </Field>
            <Field label={t("Con este otro")} htmlFor="bench-b">
              <Select id="bench-b" value={b} options={list.map((r) => r.file)} labels={(f) => { const r = list.find((x) => x.file === f); return r ? name(r) : f; }} onChange={setB} />
            </Field>
          </div>
          <table className="table">
            <thead><tr><th scope="col">{t("Medida")}</th><th scope="col" className="num">{ra.label || t(ra.mode)}</th><th scope="col" className="num">{rb.label || t(rb.mode)}</th><th scope="col">{t("Cambio")}</th></tr></thead>
            <tbody>
              {METRICS.map((m) => {
                const va = ra[m.key] as number | null | undefined;
                const vb = rb[m.key] as number | null | undefined;
                let change = t("sin dato");
                if (typeof va === "number" && typeof vb === "number" && va !== 0) {
                  // Temperatures and load compare in their own unit; everything else in percent.
                  const absolute = m.unit === "°C" || m.unit === "%";
                  const diff = absolute ? vb - va : ((vb - va) / Math.abs(va)) * 100;
                  const same = absolute ? Math.abs(diff) < 1 : Math.abs(diff) < 1;
                  const verdict = m.better === "none" ? "" : (m.better === "up" ? diff > 0 : diff < 0) ? t(", mejor") : t(", peor");
                  const unit = absolute ? (m.unit === "%" ? t(" puntos") : ` ${m.unit}`) : " %";
                  change = same ? t("igual") : `${diff > 0 ? "+" : ""}${fmt1(diff)}${unit}${verdict}`;
                }
                return (
                  <tr key={m.key}>
                    <th scope="row">{m.label}</th>
                    <td className="num">{fmtVal(va, m)}</td>
                    <td className="num">{fmtVal(vb, m)}</td>
                    <td>{change}</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
          <p className="field__hint">
            {t("Fotogramas: {a} en el primero, {b} en el segundo.", { a: t(ra.frames_source), b: t(rb.frames_source) })} {ra.frames_source !== rb.frames_source ? t("Al venir de fuentes distintas, compara los FPS con cautela.") : ""}
            {" "}{t("La temperatura del procesador es la zona térmica ACPI del portátil, no el sensor interno del chip.")}
          </p>
        </>
      ) : null}

      {list.length ? (
        <table className="table">
          <thead><tr><th scope="col">{t("Benchmark")}</th><th scope="col">{t("Modo")}</th><th scope="col" className="num">{t("FPS medios")}</th><th scope="col" className="num">{t("1 % lows")}</th><th scope="col" className="num">{t("VRAM máx.")}</th><th scope="col">{t("Fotogramas de")}</th><th scope="col"><span className="visually-hidden">{t("Acciones")}</span></th></tr></thead>
          <tbody>
            {list.map((r) => (
              <tr key={r.file}>
                <th scope="row"><span className="action__name">{r.port ? `${r.port}: ` : ""}{r.label || t("sin nombre")}</span><span className="action__hint">{r.created}, {r.seconds} s{r.frames_note ? `. ${t(r.frames_note)}` : ""}</span></th>
                <td>{t(r.mode)}</td>
                <td className="num">{fmtVal(r.avg_fps, METRICS[0])}</td>
                <td className="num">{fmtVal(r.low1_fps, METRICS[1])}</td>
                <td className="num">{fmtVal(r.vram_max_mb, METRICS[8])}</td>
                <td>{t(r.frames_source)}</td>
                <td><Button kind="quiet" title={t("Borrar «{name}»", { name: r.label || t("sin nombre") })} onClick={async () => {
                  if (!(await ask(t("¿Borrar el benchmark «{name}» del {date}?", { name: r.label || t("sin nombre"), date: r.created }), { title: t("Borrar benchmark"), kind: "warning", okLabel: t("Borrar"), cancelLabel: t("Cancelar") }))) return;
                  api.benchDelete(r.file).then(() => { reload(); document.getElementById("pf-bench")?.focus(); }).catch((e) => setErr(t(errText(e))));
                }}>{t("borrar")}</Button></td>
              </tr>
            ))}
          </tbody>
        </table>
      ) : <p className="muted">{t("Todavía no hay benchmarks.")}</p>}
    </section>
  );
}
