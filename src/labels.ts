import { t } from "./i18n";

// Spanish names for LarpCity's own options. The option list and the allowed values always
// come from the installed settings.ini; these maps only translate what is there.

export const SETTING_LABELS: Record<string, string> = {
  language: t("Idioma del menú de LarpCity"),
  resolution: t("Resolución"),
  frame_rate: t("Límite de fps del juego"),
  upscaler: t("Escalado"),
  upscaler_mode: t("Modo de escalado"),
  upscaler_sharpening: t("Nitidez del escalado"),
  hud_placement: t("Posición del radar"),
  hud_scale: t("Tamaño del radar"),
  exposure: t("Exposición"),
  frame_generation: t("Frame generation"),
  frame_generator: t("Generador de frames"),
  reflex: t("NVIDIA Reflex"),
  texture_detail: t("Detalle de texturas"),
  nvapi_cvv: t("Memoria de vídeo visible por la CPU (NVAPI)"),
  first_person: t("Vista en primera persona"),
  scaling_mode: t("Escala de render del juego"),
  taa: t("Antialiasing temporal"),
  motion_blur: t("Desenfoque de movimiento"),
  motion_blur_limit: t("Longitud máxima del desenfoque"),
  motion_blur_scale: t("Intensidad del desenfoque"),
  gamma: t("Gamma"),
  sync_interval: t("Intervalo de sincronía"),
  rt_directional_shadows: t("Sombras del sol con trazado de rayos"),
  rt_local_shadows: t("Sombras de luces locales con trazado de rayos"),
  rt_lod_light_shadows: t("Sombras de luces lejanas con trazado de rayos"),
  rt_dynamic_shadows: t("Sombras dinámicas con trazado de rayos"),
  bvh_quality: t("Calidad de la estructura de trazado (BVH)"),
  directional_shadow_quality: t("Sombras del sol"),
  global_illumination_quality: t("Iluminación global"),
  lighting_quality: t("Iluminación"),
  local_shadow_quality: t("Sombras locales"),
  mirror_quality: t("Espejos"),
  particle_quality: t("Partículas"),
  reflection_quality: t("Reflejos"),
  texture_quality: t("Calidad de texturas"),
  volumetrics_quality: t("Volumétricos"),
  water_quality: t("Agua"),
  tree_quality: t("Árboles"),
  grass_lod: t("Distancia de la hierba"),
  object_detail_distance: t("Distancia de detalle"),
  pipeline_cache_dir: t("Carpeta de la caché de pipelines"),
  keep_graphics_pipelines: t("Mantener pipelines en RAM"),
};

export const VALUE_LABELS: Record<string, string> = {
  default: t("por defecto"),
  off: t("no"),
  on: t("sí"),
  boost: t("boost"),
  native: t("nativo"),
  "ultra quality": t("ultra calidad"),
  quality: t("calidad"),
  balanced: t("equilibrado"),
  performance: t("rendimiento"),
  "ultra performance": t("ultra rendimiento"),
  full: t("completo"),
  "1 level down": t("un nivel menos"),
  "2 levels down": t("dos niveles menos"),
  low: t("bajo"),
  medium: t("medio"),
  high: t("alto"),
  ultra: t("ultra"),
  centered: t("centrado"),
  "screen edges": t("bordes de la pantalla"),
  dlss: t("DLSS"),
  fsr: t("FSR"),
  dittosr: t("DittoSR"),
  ditto: t("DittoSR"),
  mvfg: t("MVFG"),
};

export const label = (key: string, fallback?: string) => SETTING_LABELS[key] ?? fallback ?? key.replace(/_/g, " ");
export const valueLabel = (v: string) => VALUE_LABELS[v] ?? v;

// Options grouped as the graphics screen shows them. Keys missing from settings.ini are skipped.
export const MAIN_GROUP = [
  "upscaler", "upscaler_mode", "upscaler_sharpening", "frame_generation", "frame_generator", "reflex",
  "texture_detail", "resolution",
];
export const PICTURE_GROUP = ["exposure", "gamma", "motion_blur", "first_person", "hud_scale", "hud_placement"];
export const RT_GROUP = ["rt_directional_shadows", "rt_local_shadows", "rt_lod_light_shadows", "rt_dynamic_shadows", "bvh_quality"];

// Presets only use options this build documents. "default" hands the choice back to the game.
export interface Preset { id: string; name: string; line: string; values: Record<string, string>; streamBudget?: string }
export const PRESETS: Preset[] = [
  {
    id: "rendimiento",
    name: t("rendimiento"),
    line: t("DLSS en rendimiento, frame generation x2, texturas un nivel menos. Para gráficas de 8 GB."),
    values: { upscaler: "dlss", upscaler_mode: "performance", frame_generation: "2x", frame_generator: "dlss", reflex: "on", texture_detail: "1 level down", motion_blur: "off" },
  },
  {
    id: "equilibrado",
    name: t("equilibrado"),
    line: t("DLSS equilibrado, frame generation x2 y texturas completas."),
    values: { upscaler: "dlss", upscaler_mode: "balanced", frame_generation: "2x", frame_generator: "dlss", reflex: "on", texture_detail: "full", motion_blur: "default" },
  },
  {
    id: "calidad",
    name: t("calidad"),
    line: t("DLSS en calidad, frame generation x2 y texturas completas. Pide más a la gráfica."),
    values: { upscaler: "dlss", upscaler_mode: "quality", frame_generation: "2x", frame_generator: "dlss", reflex: "on", texture_detail: "full", motion_blur: "default" },
  },
];

// ---------- controls ----------

export interface ControlAction { key: string; name: string; hint: string }
export interface ControlGroup { name: string; actions: ControlAction[] }

// The ini names are pad buttons (sprint = A, which jumps). The names here say what they do.
export const CONTROL_GROUPS: ControlGroup[] = [
  {
    name: t("a pie"),
    actions: [
      { key: "move_up", name: t("Adelante"), hint: t("y acelerar con la conducción por teclado") },
      { key: "move_down", name: t("Atrás"), hint: t("y frenar con la conducción por teclado") },
      { key: "move_left", name: t("Izquierda"), hint: "" },
      { key: "move_right", name: t("Derecha"), hint: "" },
      { key: "crouch", name: t("Correr"), hint: t("botón LS del mando; claxon en el coche") },
      { key: "sprint", name: t("Saltar / confirmar"), hint: t("botón A del mando") },
      { key: "reload", name: t("Agacharse / atrás"), hint: t("botón B del mando") },
      { key: "jump", name: t("Cuerpo a cuerpo / acción"), hint: t("botón X del mando") },
      { key: "enter_vehicle", name: t("Subir o bajar del vehículo"), hint: t("botón Y del mando") },
      { key: "interact", name: t("Interactuar"), hint: t("cruceta derecha") },
      { key: "cover", name: t("Cubrirse"), hint: t("botón RB del mando") },
      { key: "weapon_wheel", name: t("Rueda de armas"), hint: t("mantener; botón LB") },
      { key: "look_behind", name: t("Mirar atrás"), hint: t("clic del stick derecho") },
      { key: "focus", name: t("Habilidad especial"), hint: t("LS y RS a la vez") },
      { key: "walk", name: t("Caminar despacio"), hint: t("mantener") },
      { key: "aim_key", name: t("Apuntar (tecla extra)"), hint: t("el clic derecho siempre apunta") },
      { key: "shoot_key", name: t("Disparar (tecla extra)"), hint: t("el clic izquierdo siempre dispara") },
    ],
  },
  {
    name: t("al volante"),
    actions: [
      { key: "handbrake", name: t("Freno de mano"), hint: t("con la conducción por teclado") },
      { key: "horn", name: t("Claxon"), hint: t("sustituye la acción a pie de esa tecla") },
      { key: "radio_wheel", name: t("Radio / menú del vehículo"), hint: "" },
      { key: "headlights", name: t("Luces"), hint: t("mantener para agacharse en el coche") },
    ],
  },
  {
    name: t("menús y cámara"),
    actions: [
      { key: "menu", name: t("Pausa / menú"), hint: t("Start") },
      { key: "pause", name: t("Pausa"), hint: "" },
      { key: "view", name: t("Cámara"), hint: t("botón View") },
      { key: "confirm", name: t("Confirmar en menús"), hint: "" },
      { key: "cancel", name: t("Atrás en menús"), hint: "" },
      { key: "dpad_up", name: t("Móvil"), hint: t("cruceta arriba") },
      { key: "dpad_down", name: t("Cambiar de personaje"), hint: t("cruceta abajo") },
      { key: "dpad_left", name: t("Radio a pie / acción"), hint: t("cruceta izquierda") },
      { key: "dpad_right", name: t("Cruceta derecha"), hint: "" },
      { key: "map", name: t("Mapa"), hint: "" },
      { key: "right_stick_mouse", name: t("Stick derecho con el ratón"), hint: t("mantener, en minijuegos") },
      { key: "left_stick_drag", name: t("Arrastrar stick izquierdo"), hint: t("puzles") },
      { key: "right_stick_drag", name: t("Arrastrar stick derecho"), hint: t("puzles con el icono R") },
    ],
  },
  {
    name: t("aviones y helicópteros"),
    actions: [
      { key: "flight_throttle_up", name: t("Motor / subir"), hint: t("solo a los mandos") },
      { key: "flight_throttle_down", name: t("Frenar / bajar"), hint: "" },
      { key: "flight_yaw_left", name: t("Timón a la izquierda"), hint: "" },
      { key: "flight_yaw_right", name: t("Timón a la derecha"), hint: "" },
      { key: "flight_pitch_down", name: t("Morro abajo"), hint: "" },
      { key: "flight_pitch_up", name: t("Morro arriba"), hint: "" },
      { key: "flight_roll_left", name: t("Alabeo a la izquierda"), hint: "" },
      { key: "flight_roll_right", name: t("Alabeo a la derecha"), hint: "" },
      { key: "flight_fire", name: t("Armas del avión"), hint: "" },
      { key: "flight_gear", name: t("Tren de aterrizaje"), hint: "" },
    ],
  },
];

// Key names this LarpCity build is known to read (from its shipped bindings and example file).
// Anything else (Insert, F keys, punctuation) is bound from the game's own F10 menu.
const LETTERS = "ABCDEFGHIJKLMNOPQRSTUVWXYZ".split("");
export const SAFE_KEYS = new Set([
  ...LETTERS, "SPACE", "ENTER", "BACKSPACE", "TAB", "SHIFT", "CTRL", "ALT", "CAPSLOCK", "ESC",
  "UP", "DOWN", "LEFT", "RIGHT", "MOUSE1", "MOUSE2", "MOUSE3", "MOUSE4", "MOUSE5",
  "NUM0", "NUM1", "NUM2", "NUM3", "NUM4", "NUM5", "NUM6", "NUM7", "NUM8", "NUM9", "NUMADD", "NUMSUBTRACT",
]);

export function keyFromEvent(e: KeyboardEvent): string | null {
  const c = e.code;
  if (/^Key[A-Z]$/.test(c)) return c.slice(3);
  if (/^Numpad[0-9]$/.test(c)) return "NUM" + c.slice(6);
  const map: Record<string, string> = {
    Space: "SPACE", Enter: "ENTER", Backspace: "BACKSPACE", Tab: "TAB", ShiftLeft: "SHIFT", ShiftRight: "SHIFT",
    ControlLeft: "CTRL", ControlRight: "CTRL", AltLeft: "ALT", AltRight: "ALT", CapsLock: "CAPSLOCK",
    ArrowUp: "UP", ArrowDown: "DOWN", ArrowLeft: "LEFT", ArrowRight: "RIGHT", NumpadAdd: "NUMADD", NumpadSubtract: "NUMSUBTRACT",
  };
  return map[c] ?? null;
}

export function keyFromMouse(button: number): string | null {
  return ({ 1: "MOUSE3", 3: "MOUSE4", 4: "MOUSE5" } as Record<number, string>)[button] ?? null;
}

export const KEY_NAMES: Record<string, string> = {
  SPACE: t("Espacio"), ENTER: t("Intro"), BACKSPACE: t("Retroceso"), TAB: "Tab", SHIFT: "Shift", CTRL: "Ctrl", ALT: "Alt",
  CAPSLOCK: t("Bloq Mayús"), ESC: "Esc", UP: "↑", DOWN: "↓", LEFT: "←", RIGHT: "→", MOUSE1: t("Clic izq."), MOUSE2: t("Clic der."),
  MOUSE3: t("Rueda"), MOUSE4: t("Ratón 4"), MOUSE5: t("Ratón 5"), NUMADD: "Num +", NUMSUBTRACT: "Num −", none: t("sin tecla"),
};
export const keyName = (k: string) => KEY_NAMES[k] ?? (k.startsWith("NUM") ? "Num " + k.slice(3) : k);
