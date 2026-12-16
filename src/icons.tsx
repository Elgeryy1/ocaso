// Line icons drawn for Ocaso: 24px grid, 1.8 stroke, round joins. Decorative: the text next to
// each one says what it is, so they are hidden from screen readers.

const PATHS: Record<string, string> = {
  jugar: "M8 5.5v13l10.5-6.5z",
  online: "M8.5 11a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM2.5 19a6 6 0 0 1 12 0M16 11a2.6 2.6 0 1 0 0-5.2M18 19a5 5 0 0 0-3-4.6",
  ports: "M4 7.5 12 3l8 4.5-8 4.5zM4 12l8 4.5 8-4.5M4 16.5 12 21l8-4.5",
  ayuda: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM9.5 9.3a2.6 2.6 0 0 1 5 .9c0 1.8-2.5 2.2-2.5 3.8M12 17.2v.1",
  ajustes: "M4 7h10M18 7h2M4 17h4M12 17h8M16 9.5a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5zM10 19.5a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5z",
  graficos: "M3.5 6.5h17v11h-17zM8 21h8M12 17.5V21M7 13.5l3-3 2.5 2.5L17 8.5",
  controles: "M7 9h10a4 4 0 0 1 4 4v1.5a2.5 2.5 0 0 1-4.6 1.4L15 14H9l-1.4 1.9A2.5 2.5 0 0 1 3 14.5V13a4 4 0 0 1 4-4zM8 11.5v3M6.5 13h3M15.5 12.5h.1M17.5 14h.1",
  mods: "M10 3.5h4v3a1.5 1.5 0 0 0 3 0v-1h3.5V10h-1a1.5 1.5 0 0 0 0 3h1v5.5H15v-1a1.5 1.5 0 0 0-3 0v1H3.5V13h1a1.5 1.5 0 0 0 0-3h-1V5.5H10z",
  traer: "M12 3v11M7.5 9.5 12 14l4.5-4.5M4 15v4.5h16V15",
  partidas: "M5 3.5h11l3 3v14H5zM8 3.5v5h7v-5M8 20.5v-6h8v6",
  rendimiento: "M4 19.5h16M6.5 16V11M10.5 16V7M14.5 16v-5M18.5 16V5",
  diagnostico: "M3 12h4l2.5-6 4 12 2.5-6H21",
  actualizar: "M20 12a8 8 0 1 1-2.4-5.7M20 4v4.5h-4.5",
  inicio: "M4 11 12 4l8 7v9h-5.5v-5.5h-5V20H4z",
  launcher: "M4 7h10M18 7h2M4 17h4M12 17h8M16 9.5a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5zM10 19.5a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5z",
  lento: "M12 21a9 9 0 1 1 9-9M12 12l4-4M3 12h2M12 3v2",
  roto: "M12 3.5 2.5 20h19zM12 10v4.5M12 17.5v.1",
  red: "M2.5 9a14 14 0 0 1 19 0M5.5 12.5a9.5 9.5 0 0 1 13 0M8.8 16a5 5 0 0 1 6.4 0M12 19.5v.1",
  ojo: "M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12zM12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM4 20 20 4",
  carpeta: "M3.5 6.5a1 1 0 0 1 1-1h5l2 2h8a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1h-15a1 1 0 0 1-1-1z",
  borroso: "M12 3.5s6 6.4 6 10.5a6 6 0 0 1-12 0c0-4.1 6-10.5 6-10.5zM9 14.5a3 3 0 0 0 3 3",
  mando: "M7 9h10a4 4 0 0 1 4 4v1.5a2.5 2.5 0 0 1-4.6 1.4L15 14H9l-1.4 1.9A2.5 2.5 0 0 1 3 14.5V13a4 4 0 0 1 4-4z",
  informe: "M6 3.5h8l4 4v13H6zM14 3.5v4h4M9 12.5h6M9 16h6",
  tirones: "M3 16l4-4 3 3 4-6 3 4 4-5",
};

export function Icon({ name, className = "rail__icon" }: { name: keyof typeof PATHS | string; className?: string }) {
  const d = PATHS[name] ?? PATHS.ayuda;
  return (
    <svg className={className} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" focusable="false">
      <path d={d} />
    </svg>
  );
}
