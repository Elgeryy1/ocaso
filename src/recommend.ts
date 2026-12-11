import { Hardware } from "./api";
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

  if (!hw.nvidia) warning = t("No he encontrado una gráfica NVIDIA. El LarpCity que instala Ocaso es la versión para NVIDIA: puede que no arranque.");

  return { console, preset, values, frameGen, gpu: gpu?.name ?? "", vramGb, reasons, warning };
}
