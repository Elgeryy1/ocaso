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
  // VODKA 0.7.5 to 0.8.1 (its settings.ini and launch options)
  display_mode: t("Modo de ventana"),
  hdr: t("HDR"),
  upscaler_sharpener: t("Filtro de nitidez"),
  ray_reconstruction: t("DLSS Ray Reconstruction"),
  neural_rendering: t("DLSS 5 Neural Rendering"),
  neural_rendering_scale: t("Escala de Neural Rendering"),
  frame_warp: t("Reflex 2 Frame Warp"),
  frame_warp_reach: t("Alcance de Frame Warp"),
  depth_of_field: t("Profundidad de campo"),
  first_person_fov: t("Campo de visión en primera persona"),
  vignette: t("Viñeta"),
  aim_vignette: t("Viñeta al apuntar"),
  dark_edges: t("Bordes oscuros"),
  heat_haze: t("Calima"),
  draw_scale: t("Distancia de dibujado"),
  crowd_density: t("Densidad de gente"),
  traffic_density: t("Densidad de tráfico"),
  rain_fix: t("Arreglo de la lluvia (F10)"),
  panel_scale: t("Tamaño del panel de rendimiento (F9)"),
  rainFix: t("Arreglo de la lluvia"),
  weatherFix: t("Arreglo del tiempo"),
  allowTearing: t("Permitir tearing"),
  vsync: t("Sincronía vertical (V-Sync)"),
  asyncCompute: t("Cómputo asíncrono"),
  subrenderWorkers: t("Hilos de subrender"),
  dlssPreset: t("Preset de DLSS"),
  mipBias: t("Sesgo de mips de texturas"),
  cardBudget: t("Presupuesto de memoria de la gráfica"),
  keptMipsMb: t("Caché de texturas retenidas"),
  dstorageCacheGb: t("Caché de DirectStorage"),
  // VODKA 0.7.6 to 0.8.1
  hdr_peak_brightness: t("Brillo máximo HDR"),
  hdr_black_level: t("Nivel de negro HDR"),
  hdr_brightness: t("Brillo HDR"),
  hdr_paper_white: t("Blanco de la interfaz HDR"),
  perf_alerts: t("Avisos de rendimiento"),
  left_stick_sensitivity: t("Sensibilidad del stick izquierdo"),
  left_stick_curve: t("Curva del stick izquierdo"),
  right_stick_sensitivity: t("Sensibilidad del stick derecho"),
  right_stick_curve: t("Curva del stick derecho"),
  panel_position: t("Posición de los paneles F9/F10"),
  menu_scale: t("Tamaño del menú F10"),
  overlay_opacity: t("Opacidad de los paneles"),
  ultrawide: t("Modo ultrapanorámico"),
  overlayTheme: t("Colores de los paneles"),
};

// What each VODKA option does and what it costs, in Ocaso's words.
export const VODKA_ABOUT: Record<string, string> = {
  resolution: t("El tamaño de imagen con el que arranca VODKA. Se da al arrancar, no va en settings.ini."),
  display_mode: t("Sin bordes ocupa la pantalla entera; ventana deja ver el escritorio. No cambia los fps."),
  hdr: t("Salida HDR si tu pantalla y Windows la tienen activada."),
  frame_rate: t("Límite de fps del propio juego. Más alto pide más a la CPU y a la gráfica."),
  upscaler: t("Renderiza a menos resolución y reconstruye la imagen: más fps a cambio de algo de nitidez. «Por defecto» elige DLSS en NVIDIA y FSR en las demás."),
  upscaler_mode: t("Cuánto baja la resolución interna. Rendimiento da más fps; calidad y nativo, mejor imagen con menos fps."),
  upscaler_sharpening: t("Nitidez añadida tras el escalado. Casi no cuesta fps; demasiada crea halos."),
  upscaler_sharpener: t("Qué filtro aplica la nitidez: RCAS (el de FSR) o CAS. Coste parecido."),
  ray_reconstruction: t("DLSS limpia el ruido del trazado de rayos con IA. Solo con escalado DLSS y el componente Ray Reconstruction; cuesta algo de fps y VRAM."),
  neural_rendering: t("Experimental. DLSS 5 retoca la imagen con una red neuronal. Necesita escalado activo y una RTX; baja los fps y usa bastante VRAM."),
  neural_rendering_scale: t("A qué resolución trabaja Neural Rendering. 25 % es lo que menos VRAM y fps cuesta; 100 % lo que más."),
  frame_generation: t("Inventa frames entre los renderizados: ves más fps, pero el juego responde al ritmo de los renderizados y la latencia sube un poco."),
  frame_generator: t("Quién genera los frames. DLSS en RTX 40/50, FSR en cualquier gráfica (solo 2×), XeSS 2× (hasta 4× en Intel Arc)."),
  reflex: t("NVIDIA Reflex reduce la cola de frames para que el juego responda antes. Boost además mantiene la gráfica a más frecuencia (más consumo)."),
  frame_warp: t("Experimental. Reflex 2 mueve la imagen ya hecha hacia donde apuntas justo antes de mostrarla: menos latencia al girar. Necesita RTX, escalado activo y el componente Frame Warp; funciona con la generación de frames DLSS, no con la de FSR o XeSS."),
  frame_warp_reach: t("Cuántos grados puede corregir Frame Warp. 1,9° es el modo limpio; más alcance corrige giros más rápidos pero emborrona los bordes."),
  texture_detail: t("Resolución de las texturas. Bajar un nivel ahorra mucha VRAM; útil en gráficas de 8 GB o menos."),
  depth_of_field: t("Desenfoque del fondo. Quitarlo ahorra algo de GPU; VODKA lo marca como experimental."),
  first_person: t("Cámara en primera persona."),
  first_person_fov: t("Ángulo de visión en primera persona. Más grados muestran más escena y piden algo más a la gráfica."),
  vignette: t("Oscurecimiento de las esquinas. Sin coste apreciable; experimental en VODKA."),
  aim_vignette: t("Oscurecimiento al apuntar. Sin coste apreciable; experimental en VODKA."),
  dark_edges: t("Bordes oscuros de la imagen. Sin coste apreciable; experimental en VODKA."),
  heat_haze: t("Distorsión del aire caliente. Quitarla ahorra un poco de GPU; experimental en VODKA."),
  draw_scale: t("Hasta dónde se dibuja el mundo. Más distancia pide más CPU, GPU y VRAM."),
  crowd_density: t("Cuánta gente hay por la calle. Más gente pide más CPU."),
  traffic_density: t("Cuántos coches circulan. Más tráfico pide más CPU."),
  scaling_mode: t("Escala de render propia del juego, aparte del escalado. Por debajo de 1/1 da fps y quita nitidez."),
  taa: t("Antialiasing temporal del juego. Cambia el suavizado de bordes; poco coste."),
  motion_blur: t("Desenfoque al moverse. Quitarlo da algo de fps y una imagen más limpia."),
  motion_blur_limit: t("Longitud máxima del desenfoque de movimiento."),
  motion_blur_scale: t("Intensidad del desenfoque de movimiento."),
  gamma: t("Brillo de los tonos medios. Sin coste."),
  sync_interval: t("Cada cuántos refrescos de la pantalla se muestra un frame. 1 es lo normal; más alto limita los fps."),
  rain_fix: t("Experimental. Arreglo de la lluvia desde el menú F10. «Por defecto» sigue la opción de arranque de abajo."),
  panel_scale: t("Tamaño del panel de rendimiento de VODKA (F9) y de su texto. Sin coste."),
  rainFix: t("Experimental. Activa el arreglo de la lluvia al arrancar (LARP_RAIN_FIX)."),
  weatherFix: t("Experimental. Activa el arreglo del tiempo al arrancar (LARP_WEATHER_FIX)."),
  allowTearing: t("Permite mostrar frames sin esperar al refresco: menos latencia, puede verse un corte horizontal."),
  vsync: t("Espera al refresco de la pantalla: sin cortes, pero más latencia."),
  asyncCompute: t("Trabajo de cómputo en paralelo en la gráfica. Desactívalo solo si te da cuelgues o fallos gráficos."),
  subrenderWorkers: t("Hilos de CPU que preparan el render. Automático los ajusta a tus hilos; fijarlos solo si sabes que te va mejor."),
  dlssPreset: t("Qué modelo de DLSS usa el escalado. Por defecto deja elegir a DLSS; los presets nuevos (K, L, M) son más nítidos y algo más caros."),
  mipBias: t("Valores negativos dan texturas más nítidas y más parpadeo; positivos, más suaves. Poco coste."),
  cardBudget: t("Cuánta VRAM deja usar VODKA (--card-budget). Por defecto lo calcula solo; bájalo si se te llena la memoria."),
  keptMipsMb: t("Cuánta VRAM guarda para texturas que ya cargó. Más ayuda en gráficas de 16 a 32 GB; en 8 GB, mejor por defecto."),
  dstorageCacheGb: t("Tamaño de la caché en disco de DirectStorage. Más ocupa más disco y acelera cargas repetidas."),
  hdr_peak_brightness: t("El brillo máximo que el juego da por bueno en HDR. Ponlo cerca del de tu pantalla; «ajustar a mi pantalla» lo lee de Windows."),
  hdr_black_level: t("Lo oscuras que salen las sombras en HDR. 50 es el neutro."),
  hdr_brightness: t("Brillo general de la imagen HDR. 50 es el neutro."),
  hdr_paper_white: t("Brillo del HUD y los menús en HDR. 203 nits es la referencia; súbelo si los ves apagados."),
  perf_alerts: t("Los avisos de VODKA durante la partida (memoria llena, shaders compilándose). Automático solo avisa cuando importa."),
  left_stick_sensitivity: t("Cuánto responde el stick izquierdo del mando. 100 % es lo normal."),
  left_stick_curve: t("Lineal responde igual en todo el recorrido; cuadrática da más precisión en movimientos pequeños."),
  right_stick_sensitivity: t("Velocidad de la cámara con el stick derecho. 100 % es lo normal."),
  right_stick_curve: t("Lineal responde igual en todo el recorrido; cuadrática da más precisión al apuntar."),
  panel_position: t("En qué esquina salen los paneles de VODKA (F9 y F10)."),
  menu_scale: t("Tamaño del menú F10 de VODKA. Sin coste."),
  overlay_opacity: t("Lo opaco que es el fondo de los paneles de VODKA. Sin coste."),
  ultrawide: t("Imagen 21:9 o más ancha sin bandas negras. Ocaso lo activa solo si tu pantalla lo es; aquí puedes forzarlo."),
  overlayTheme: t("Los colores de los paneles de VODKA. «Ocaso» usa los del launcher; los demás son los de VODKA."),
};

export const VODKA_CATEGORY: Record<string, string> = {
  pantalla: t("pantalla"),
  calidad: t("calidad gráfica"),
  upscaling: t("escalado"),
  frame_gen: t("generación de frames"),
  latencia: t("latencia"),
  ray_tracing: t("trazado de rayos"),
  cpu_streaming: t("CPU y streaming"),
  memoria: t("memoria"),
  overlay: t("paneles de VODKA"),
  mando: t("mando"),
  experimental: t("funciones experimentales"),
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
  xess: t("XeSS"),
  borderless: t("sin bordes"),
  windowed: t("ventana"),
  rcas: "RCAS",
  cas: "CAS",
  auto: t("automático"),
  nis: "NIS",
  always: t("siempre"),
  linear: t("lineal"),
  quadratic: t("cuadrática"),
  "top-left": t("arriba a la izquierda"),
  "top-right": t("arriba a la derecha"),
  "bottom-left": t("abajo a la izquierda"),
  "bottom-right": t("abajo a la derecha"),
  ocaso: "Ocaso",
  ember: "Ember",
  obsidian: "Obsidian",
  paper: "Paper",
  vice: "Vice",
  ocean: "Ocean",
  leonida: "Leonida",
  zinc: "Zinc",
  chalk: "Chalk",
  ink: "Ink",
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
