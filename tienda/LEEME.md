# Tienda de mods de Ocaso

Ocaso lee `catalogo.json` de aquí en cada visita a «tienda» y solo enseña los mods del port que estás usando (LarpCity o VODKA). Añadir o actualizar un mod es cambiar este archivo: no hace falta una versión nueva de Ocaso.

Lo que debe cumplir cada mod (Ocaso rechaza lo que no lo cumpla):

- **Código abierto**, con licencia, y para el modo historia sin conexión: nada de trampas para jugar en línea.
- **Su archivo es una versión publicada en su propio GitHub** (`page` + `/releases/download/…`) y lleva su **SHA-256**. Si el hash no coincide, no se instala.
- **Dónde van sus archivos, según su propia guía:** `library` (la carpeta del zip que va a `mods` del port, gestionada por la página «mods» de Ocaso) y/o `beside_exe` (junto al exe: `bin\` en LarpCity, junto a `vodka.exe` en VODKA). Lo que sustituya se guarda y vuelve al quitarlo.
- `trainer: true` si tiene trucos (vida infinita, dinero…): se carga en historia y sandbox, nunca en co-op.
- `loader`: el archivo por el que se carga (por ejemplo `xinput1_4.dll`). Dos mods con el mismo no se instalan a la vez.
- `keep`: archivos de ajustes del jugador que nunca se sobrescriben.
