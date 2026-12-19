# Tienda de mods de Ocaso

Ocaso lee el catálogo de aquí en cada visita a «tienda» y solo enseña los mods del port que estás usando (LarpCity o VODKA). Añadir o actualizar un mod es cambiar el catálogo: no hace falta una versión nueva de Ocaso.

| Archivo | Lo lee |
|---|---|
| `catalogo-3.json` | Ocaso 2.2.0 y posteriores (categorías, fichas en dos idiomas, packs, versiones anteriores) |
| `catalogo-2.json` | Ocaso 2.1.10 a 2.1.12 (congelado: solo se quitan mods rotos) |
| `catalogo.json` | Ocaso 2.1.9 (congelado) |

## Lo que debe cumplir cada mod

Ocaso rechaza lo que no lo cumpla, y `comprobar.mjs` también:

- **Código abierto y con licencia**, para el modo historia o el sandbox sin conexión. Nada de trampas para jugar en línea, nada que salte protecciones del juego o del sistema.
- **Su archivo es una versión publicada en su propio GitHub** (`page` + `/releases/download/…`), de 512 MB como mucho (Ocaso 3.1.0 y anteriores: 256 MB), con su **SHA-256** y su tamaño. Si el hash no coincide, no se instala.
- **Se instala copiando archivos**: nada de instaladores `.exe`, scripts que haya que ejecutar ni parches al ejecutable o a los archivos del juego.
- **Sus archivos van donde dice su propia guía.** Los puertos solo se marcan como compatibles (`ports`) cuando su documentación lo dice.

## Campos de cada mod

- `id`, `name`, `author`, `page`, `license`.
- `category`: `gameplay`, `vehicles`, `graphics`, `performance`, `textures`, `characters`, `clothing`, `sound`, `roleplay`, `ai`, `combat`, `cameras`, `interface`, `controllers`, `maps`, `menus`, `frameworks` o `tools`.
- `featured` (sale en «destacados»), `experimental` (versión de prueba, sin probar en LarpCity o que cambia mucho el juego: la ficha lo avisa).
- `about` / `about_en`, `how` / `how_en`: qué hace y cómo se usa, en español y en inglés.
- `images`: capturas del propio GitHub del mod (`raw.githubusercontent.com/<su repo>/…`, `github.com/<su repo>/raw/…` o adjuntos de GitHub). Ocaso las descarga él y no carga nada de otros sitios.
- `trainer: true` si tiene trucos: se carga en historia y sandbox, nunca en co-op.
- `loader`: el archivo por el que se carga (`xinput1_4.dll`, `winmm.dll`…). Dos mods con el mismo no se instalan a la vez.
- `requires`: mods de la tienda que necesita; Ocaso los instala antes (el jugador ve la lista y dice que sí). `"a|b"` es «uno de los dos»: un plugin de ViceHook funciona con Kerosene (que ya trae ViceHook) o con ViceHook solo. Mientras un mod esté instalado, lo que necesita no se puede quitar.
- `conflicts`: mods con los que no funciona. Además, Ocaso nunca deja que un mod pise un archivo de otro mod con contenido distinto.
- `hotkeys` (opcional): las teclas que el mod usa en cualquier momento de la partida, como abrir su menú o encender algo, escritas como `F11` o `Ctrl+Shift+O` (hasta tres teclas: primero `Ctrl`, `Shift` y `Alt`, y una tecla al final; como mucho 8 por mod). No se ponen las teclas de dentro de su menú ni las del propio juego. Ocaso avisa, sin impedir nada, cuando un mod usa una tecla del port o de otro mod instalado. LarpCity usa de F5 a F10 (F9 rendimiento, F10 ajustes) y VODKA además F11 (descartar avisos, desde 0.7.6). Un mod y otro que necesita (`requires`) no cuentan como choque. Una build puede traer su propio `hotkeys` si esa versión cambió de teclas.
- `builds`: una por versión, la más nueva primero. Cada una con `ports`, `version`, `date` (AAAA-MM-DD), `changelog`, `url`, `sha256`, `size` y dónde van sus archivos:
  - `library`: la carpeta del zip que va a la biblioteca de mods de Ocaso (la carpeta `mods` del port).
  - `library_only`: qué archivos de esa carpeta se usan.
  - `beside_exe`: lo que va junto al ejecutable (`bin\` en LarpCity, junto a `vodka.exe` en VODKA), con `beside_base` (la parte del camino del zip que se quita) y `beside_dir` (la subcarpeta de destino, por ejemplo `scripts/` o `plugins/` para VISE).
  - `keep`: ajustes del jugador que nunca se sobrescriben ni se borran.
  - `hotkeys` (opcional): las teclas de esa versión, cuando no son las del mod.

Lo que un mod sustituye se guarda y vuelve al quitarlo. Ocaso guarda las descargas de las últimas versiones, así que se puede volver a una anterior aunque ya no esté en el catálogo, y apunta cada instalación, actualización y desinstalación en un historial.

## Packs

`packs` agrupa mods que funcionan juntos (`id`, `name`, `name_en`, `about`, `about_en`, `mods`). Ocaso calcula el orden con sus dependencias y se niega si dos chocan; `comprobar.mjs` lo comprueba para cada port. Si un pack necesita una alternativa concreta de un `"a|b"`, ponla en su lista antes (por ejemplo `vicehook` antes de un plugin de ViceHook en un pack con VISE, porque Kerosene y VISE no van juntos).

## Comprobación automática

`node tienda/comprobar.mjs` comprueba las reglas sin conexión. Con `--online` además baja cada archivo y comprueba su hash y tamaño, que el repositorio exista, no esté archivado y conserve la licencia. Con `--novedades` propone versiones nuevas de cada mod y apunta proyectos de GitHub que parecen mods nuevos.

El flujo `.github/workflows/tienda.yml` lo hace en cada cambio de esta carpeta y cada día. Lo que encuentra va a una incidencia «Revisión de la tienda» y, si hay versiones nuevas, a una *pull request* en borrador. **Nada llega a los jugadores hasta que una persona lo revisa y lo une a `main`.** Antes de aceptar una versión nueva, mira que su zip tenga la misma estructura que la anterior.
