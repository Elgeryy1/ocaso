import { Hardware } from "./api";
import { Machine } from "./api-vodka-graphics";
import { PRESETS } from "./labels";
import { t } from "./i18n";

// What Ocaso suggests for a PC, from what it can read: the graphics card's name and memory. The
// numbers come from the tests on an 8 GB laptop card: Series X does not fit in 8 GB (13 to 18 fps),
// Series S does, and the "rendimiento" profile is the one that kept it smooth.

export interface Recommendation {
  console: "s" | "x";
  preset: (typeof PRESETS)[number];
  values: Record<string, string>;
  frameGen: boolean;
  gpu: string;
  vramGb: number | null;
  reasons: string[];
  warning: string | null;
}

export function recommend(hw: Hardware): Recommendation {
  const gpu = [...hw.gpus].sort((a, b) => b.vram_mb - a.vram_mb)[0];
  const vramGb = gpu ? gpu.vram_mb / 1024 : null;
  const laptop = !!gpu && /laptop|max-q|mobile/i.test(gpu.name);
  const frameGen = (hw.rtx_gen ?? 0) >= 40;
  const reasons: string[] = [];
  let warning: string | null = null;

  const console: "s" | "x" = vramGb !== null && vramGb >= 11.5 ? "x" : "s";
  reasons.push(
    console === "s"
      ? vramGb !== null
        ? t("Tu gráfica tiene {gb} GB de memoria: el modo Series S cabe; el Series X no y va a tirones.", { gb: Math.round(vramGb) })
        : t("No he podido leer la memoria de tu gráfica: Series S es lo más seguro.")
      : t("Tu gráfica tiene {gb} GB de memoria: cabe el modo Series X, el de más detalle.", { gb: Math.round(vramGb ?? 0) }),
  );

  let id = "equilibrado";
  if (vramGb === null || vramGb <= 8.5 || laptop) id = "rendimiento";
  else if (vramGb >= 15 && !laptop) id = "calidad";
  const preset = PRESETS.find((p) => p.id === id) ?? PRESETS[0];
  reasons.push(
    id === "rendimiento"
      ? laptop ? t("Es una gráfica de portátil: el perfil rendimiento da más fps sin que se note mucho.") : t("Con esa memoria, el perfil rendimiento es el que mejor va.")
      : id === "calidad" ? t("Tu gráfica va sobrada: perfil calidad.") : t("Perfil equilibrado: buena imagen sin pedirle demasiado a la gráfica."),
  );

  const values = { ...preset.values };
  if (!frameGen) {
    values.frame_generation = "off";
    reasons.push(t("Tu gráfica no tiene la generación de frames de DLSS (es de la serie RTX 40 en adelante): la dejo apagada."));
  } else {
    reasons.push(t("Generación de frames x2 encendida: casi duplica los fps que ves."));
  }

  if (!hw.nvidia) warning = t("No he encontrado una gráfica NVIDIA. VODKA y la generación de frames de DLSS son para NVIDIA; LarpCity tiene versiones para AMD e Intel Arc, y Ocaso baja la de tu gráfica.");

  return { console, preset, values, frameGen, gpu: gpu?.name ?? "", vramGb, reasons, warning };
}

// ---------- VODKA ----------
// The five profiles are computed by the backend from the real machine (hw_profiles.rs); this only
// says which one to start with, by the same rule as above, and explains the backend's notes.

export function recommendVodkaProfile(m: Machine): { id: string; reason: string } {
  const vramGb = m.card.vram_mb ? m.card.vram_mb / 1024 : null;
  if (vramGb === null || vramGb <= 8.5 || m.laptop) {
    return { id: "rendimiento", reason: m.laptop
      ? t("Recomendado: máximo rendimiento. Es una gráfica de portátil: es el perfil que menos memoria y calor pide.")
      : t("Recomendado: máximo rendimiento. Con 8 GB o menos de VRAM es el que mejor va.") };
  }
  if (vramGb >= 15) return { id: "calidad", reason: t("Recomendado: máxima calidad. Tu gráfica tiene memoria de sobra.") };
  return { id: "equilibrado", reason: t("Recomendado: equilibrado. Buena imagen sin llenar la memoria de la gráfica.") };
}

const NOTES: Record<string, string> = {
  fg_generated: t("Con generación de frames 2×, la mitad de los fps que ves son generados: la imagen va más fluida, pero el juego responde al ritmo de los renderizados."),
  latency_no_fg: t("Sin generación de frames: todos los fps son renderizados y la respuesta es la más rápida. Reflex en modo boost."),
  vram_8: t("Con 8 GB de VRAM, Series S y nada de texturas extra, para no llenar la memoria (VODKA arregló en 0.5.4 que DLSS FG se apagara pasados unos 7 GB)."),
  few_threads: t("Tu CPU tiene pocos hilos: menos distancia de dibujado, gente y tráfico para que no se quede corta."),
  low_ram: t("Con menos de 16 GB de RAM, menos gente y tráfico."),
  warp_on: t("Reflex 2 Frame Warp encendido con alcance 1,9°, el modo limpio."),
  warp_no_fsr_fg: t("Tu RTX no tiene generación de frames DLSS, y Frame Warp se pausa con la de FSR: la generación queda apagada."),
  nr_on: t("Neural Rendering encendido al 25 %, lo que menos VRAM y fps cuesta."),
  nr_vram: t("Neural Rendering queda apagado: con menos de 10 GB de VRAM no cabe junto al resto."),
  nr_driver: t("Neural Rendering queda apagado: pide el driver de NVIDIA 610.88 o más nuevo."),
  laptop: t("Portátil: conecta el cargador y usa el modo de máximo rendimiento de Windows para estos valores."),
};

export const profileNote = (code: string) => NOTES[code] ?? code;
