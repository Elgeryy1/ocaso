// Spanish names for LarpCity's own options. The option list and the allowed values always
// come from the installed settings.ini; these maps only translate what is there.

export const SETTING_LABELS: Record<string, string> = {
  language: "Idioma del menú de LarpCity",
  resolution: "Resolución",
  frame_rate: "Límite de fps del juego",
  upscaler: "Escalado",
  upscaler_mode: "Modo de escalado",
  upscaler_sharpening: "Nitidez del escalado",
  hud_placement: "Posición del radar",
  hud_scale: "Tamaño del radar",
  exposure: "Exposición",
  frame_generation: "Frame generation",
  frame_generator: "Generador de frames",
  reflex: "NVIDIA Reflex",
  texture_detail: "Detalle de texturas",
  nvapi_cvv: "Memoria de vídeo visible por la CPU (NVAPI)",
  first_person: "Vista en primera persona",
  scaling_mode: "Escala de render del juego",
  taa: "Antialiasing temporal",
  motion_blur: "Desenfoque de movimiento",
  motion_blur_limit: "Longitud máxima del desenfoque",
  motion_blur_scale: "Intensidad del desenfoque",
  gamma: "Gamma",
  sync_interval: "Intervalo de sincronía",
  rt_directional_shadows: "Sombras del sol con trazado de rayos",
  rt_local_shadows: "Sombras de luces locales con trazado de rayos",
  rt_lod_light_shadows: "Sombras de luces lejanas con trazado de rayos",
  rt_dynamic_shadows: "Sombras dinámicas con trazado de rayos",
  bvh_quality: "Calidad de la estructura de trazado (BVH)",
  directional_shadow_quality: "Sombras del sol",
  global_illumination_quality: "Iluminación global",
  lighting_quality: "Iluminación",
  local_shadow_quality: "Sombras locales",
  mirror_quality: "Espejos",
  particle_quality: "Partículas",
  reflection_quality: "Reflejos",
  texture_quality: "Calidad de texturas",
  volumetrics_quality: "Volumétricos",
  water_quality: "Agua",
  tree_quality: "Árboles",
  grass_lod: "Distancia de la hierba",
  object_detail_distance: "Distancia de detalle",
  pipeline_cache_dir: "Carpeta de la caché de pipelines",
  keep_graphics_pipelines: "Mantener pipelines en RAM",
};

export const VALUE_LABELS: Record<string, string> = {
  default: "por defecto",
  off: "no",
  on: "sí",
  boost: "boost",
  native: "nativo",
  "ultra quality": "ultra calidad",
  quality: "calidad",
  balanced: "equilibrado",
  performance: "rendimiento",
  "ultra performance": "ultra rendimiento",
  full: "completo",
  "1 level down": "un nivel menos",
  "2 levels down": "dos niveles menos",
  low: "bajo",
  medium: "medio",
  high: "alto",
  ultra: "ultra",
  centered: "centrado",
  "screen edges": "bordes de la pantalla",
  dlss: "DLSS",
  fsr: "FSR",
  dittosr: "DittoSR",
  ditto: "DittoSR",
  mvfg: "MVFG",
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
    name: "rendimiento",
    line: "DLSS en rendimiento, frame generation x2, texturas un nivel menos. Para gráficas de 8 GB.",
    values: { upscaler: "dlss", upscaler_mode: "performance", frame_generation: "2x", frame_generator: "dlss", reflex: "on", texture_detail: "1 level down", motion_blur: "off" },
  },
  {
    id: "equilibrado",
    name: "equilibrado",
    line: "DLSS equilibrado, frame generation x2 y texturas completas.",
    values: { upscaler: "dlss", upscaler_mode: "balanced", frame_generation: "2x", frame_generator: "dlss", reflex: "on", texture_detail: "full", motion_blur: "default" },
  },
  {
    id: "calidad",
    name: "calidad",
    line: "DLSS en calidad, frame generation x2 y texturas completas. Pide más a la gráfica.",
    values: { upscaler: "dlss", upscaler_mode: "quality", frame_generation: "2x", frame_generator: "dlss", reflex: "on", texture_detail: "full", motion_blur: "default" },
  },
];

// ---------- controls ----------

export interface ControlAction { key: string; name: string; hint: string }
export interface ControlGroup { name: string; actions: ControlAction[] }

// The ini names are pad buttons (sprint = A, which jumps). The names here say what they do.
export const CONTROL_GROUPS: ControlGroup[] = [
  {
    name: "a pie",
    actions: [
      { key: "move_up", name: "Adelante", hint: "y acelerar con la conducción por teclado" },
      { key: "move_down", name: "Atrás", hint: "y frenar con la conducción por teclado" },
      { key: "move_left", name: "Izquierda", hint: "" },
      { key: "move_right", name: "Derecha", hint: "" },
      { key: "crouch", name: "Correr", hint: "botón LS del mando; claxon en el coche" },
      { key: "sprint", name: "Saltar / confirmar", hint: "botón A del mando" },
      { key: "reload", name: "Agacharse / atrás", hint: "botón B del mando" },
      { key: "jump", name: "Cuerpo a cuerpo / acción", hint: "botón X del mando" },
      { key: "enter_vehicle", name: "Subir o bajar del vehículo", hint: "botón Y del mando" },
      { key: "interact", name: "Interactuar", hint: "cruceta derecha" },
      { key: "cover", name: "Cubrirse", hint: "botón RB del mando" },
      { key: "weapon_wheel", name: "Rueda de armas", hint: "mantener; botón LB" },
      { key: "look_behind", name: "Mirar atrás", hint: "clic del stick derecho" },
      { key: "focus", name: "Habilidad especial", hint: "LS y RS a la vez" },
      { key: "walk", name: "Caminar despacio", hint: "mantener" },
      { key: "aim_key", name: "Apuntar (tecla extra)", hint: "el clic derecho siempre apunta" },
      { key: "shoot_key", name: "Disparar (tecla extra)", hint: "el clic izquierdo siempre dispara" },
    ],
  },
  {
    name: "al volante",
    actions: [
      { key: "handbrake", name: "Freno de mano", hint: "con la conducción por teclado" },
      { key: "horn", name: "Claxon", hint: "sustituye la acción a pie de esa tecla" },
      { key: "radio_wheel", name: "Radio / menú del vehículo", hint: "" },
      { key: "headlights", name: "Luces", hint: "mantener para agacharse en el coche" },
    ],
  },
  {
    name: "menús y cámara",
    actions: [
      { key: "menu", name: "Pausa / menú", hint: "Start" },
      { key: "pause", name: "Pausa", hint: "" },
      { key: "view", name: "Cámara", hint: "botón View" },
      { key: "confirm", name: "Confirmar en menús", hint: "" },
      { key: "cancel", name: "Atrás en menús", hint: "" },
      { key: "dpad_up", name: "Móvil", hint: "cruceta arriba" },
      { key: "dpad_down", name: "Cambiar de personaje", hint: "cruceta abajo" },
      { key: "dpad_left", name: "Radio a pie / acción", hint: "cruceta izquierda" },
      { key: "dpad_right", name: "Cruceta derecha", hint: "" },
      { key: "map", name: "Mapa", hint: "" },
      { key: "right_stick_mouse", name: "Stick derecho con el ratón", hint: "mantener, en minijuegos" },
      { key: "left_stick_drag", name: "Arrastrar stick izquierdo", hint: "puzles" },
      { key: "right_stick_drag", name: "Arrastrar stick derecho", hint: "puzles con el icono R" },
    ],
  },
  {
    name: "aviones y helicópteros",
    actions: [
      { key: "flight_throttle_up", name: "Motor / subir", hint: "solo a los mandos" },
      { key: "flight_throttle_down", name: "Frenar / bajar", hint: "" },
      { key: "flight_yaw_left", name: "Timón a la izquierda", hint: "" },
      { key: "flight_yaw_right", name: "Timón a la derecha", hint: "" },
      { key: "flight_pitch_down", name: "Morro abajo", hint: "" },
      { key: "flight_pitch_up", name: "Morro arriba", hint: "" },
      { key: "flight_roll_left", name: "Alabeo a la izquierda", hint: "" },
      { key: "flight_roll_right", name: "Alabeo a la derecha", hint: "" },
      { key: "flight_fire", name: "Armas del avión", hint: "" },
      { key: "flight_gear", name: "Tren de aterrizaje", hint: "" },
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
  SPACE: "Espacio", ENTER: "Intro", BACKSPACE: "Retroceso", TAB: "Tab", SHIFT: "Shift", CTRL: "Ctrl", ALT: "Alt",
  CAPSLOCK: "Bloq Mayús", ESC: "Esc", UP: "↑", DOWN: "↓", LEFT: "←", RIGHT: "→", MOUSE1: "Clic izq.", MOUSE2: "Clic der.",
  MOUSE3: "Rueda", MOUSE4: "Ratón 4", MOUSE5: "Ratón 5", NUMADD: "Num +", NUMSUBTRACT: "Num −", none: "sin tecla",
};
export const keyName = (k: string) => KEY_NAMES[k] ?? (k.startsWith("NUM") ? "Num " + k.slice(3) : k);
