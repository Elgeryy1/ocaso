# Ocaso

Launcher para [LarpCity](https://github.com/larpcity/larp), fácil para quien empieza y completo para quien sabe.

LarpCity ejecuta en Windows la versión de Xbox Series de un juego. Ocaso lo maneja por ti: lo instala, encuentra el juego, mira tu PC y deja los ajustes que mejor le van. Necesitas **tu propia copia del juego**: Ocaso no la incluye ni la descarga.

## Qué trae

- **Asistente de primera vez.** Busca LarpCity en tu PC o lo descarga de sus versiones oficiales (comprobando el archivo), encuentra la carpeta del juego, mira tu gráfica y elige consola (Series S o X) y perfil de gráficos.
- **Modo fácil y modo experto.** El fácil enseña solo jugar, co-op, ports, ayuda y ajustes. El experto, todo: gráficos opción por opción, controles, mods, partidas con copias de seguridad, rendimiento, diagnóstico y actualización de LarpCity.
- **Varios ports, descargables desde la app.** Ocaso conoce los tres mejores proyectos para jugar en PC y lee su última versión en GitHub al momento:
  - [LarpCity](https://github.com/larpcity/larp): el más usado. Ocaso lo instala y lo controla del todo (gráficos, controles, mods, partidas, co-op).
  - [ReVIctory](https://github.com/ReTerryDavis/ReVIctory): Ocaso lo instala en su propia carpeta y lo abre con tu juego; se ajusta desde su propio menú. Pensado sobre todo para AMD.
  - [Darner](https://github.com/tyr0nsur/Darner): un solo `darner.exe`. Ocaso lo instala en su propia carpeta, lo abre con tu juego y lo mantiene al día.

  Toda descarga se comprueba con el SHA-256 que publica GitHub. Puedes tener varios a la vez y quitar uno de la lista nunca borra su carpeta; al actualizar, la versión anterior se guarda como `.bak`.
- **Traer tu partida.** Desde la Xbox (con [Save Garage](https://github.com/NotHGM/save-garage), que la baja de la nube con tu sesión de la app de Xbox), desde la PS5 (en pruebas, con [gta6-ps5-to-victory](https://github.com/Noamb15/gta6-ps5-to-victory) y una copia descifrada), desde otro port de este PC o desde cualquier carpeta o zip. Ocaso no descifra ni cambia la partida: comprueba que sus dos partes van juntas, guarda antes lo que había y la lee de nuevo al escribirla.
- **¿Qué port va mejor en tu PC?** El benchmark mide LarpCity, Darner o ReVIctory (con PresentMon) y los ordena.
- **Modo portátil.** Con batería juega con el perfil rendimiento y en Series S; con el cargador vuelve tu configuración. Avisa si la gráfica pasa de 87 °C.
- **Discord.** Muestra a qué port juegas y, si quieres, deja que tus amigos se unan a tu co-op desde Discord (necesita un ID de aplicación de Discord; en pruebas).
- **Co-op guiado.** Dos caminos, «monto la partida» y «me uno», con pasos que se marcan solos. La partida del co-op puede salir de tu historia o de tu sandbox.
- **Ayuda con arreglos en un clic.** «Me va lento», «se ve borroso», «no encuentra el juego», «mi amigo no se puede unir»... cada problema explicado y, si se puede, con un botón que lo arregla.
- **Se actualiza sola** desde las releases de este repositorio, con instaladores firmados.
- **Modo consola** opcional: una cuenta de Windows aparte que arranca directamente en Ocaso a pantalla completa y se maneja con mando.

Ocaso nunca borra ni mueve la caché de shaders y pipelines, hace copia de cada archivo de configuración antes de cambiarlo y no desactiva ninguna protección de Windows.

## Instalar

Descarga `Ocaso_x.y.z_x64-setup.exe` de la [última release](https://github.com/Elgeryy1/ocaso/releases/latest) y ábrelo. Desde ahí, Ocaso se actualiza solo.

## Co-op

El co-op usa [larp-gta6-coop](https://github.com/marcuslennander-svg/larp-gta6-coop), un mod de la comunidad. **Ocaso no trae sus archivos**: su repositorio no publica una licencia que permita repartirlos. Para usarlo:

- pídele `coop_mod.dll` y `coop-bot.exe` a quien te pasó Ocaso y añádelos en Co-op, «añadir el mod co-op»; o
- compílalo tú: `powershell -ExecutionPolicy Bypass -File scripts\build-coop-mod.ps1` (necesita git, Rust y las Build Tools de Visual Studio). El script descarga su código, aplica `patches/larp-gta6-coop.patch` (teclas que no chocan con LarpCity y el arreglo del jugador invisible en algunos capítulos) y lo deja donde Ocaso lo busca.

## Desarrollo

```powershell
npm install
npm run dev          # interfaz en el navegador con datos de ejemplo
npx tauri dev        # la app de verdad
```

Publicar una versión (necesita la clave privada de actualizaciones, que no está en el repositorio):

```powershell
powershell -ExecutionPolicy Bypass -File scripts\release.ps1 -Notes "qué cambia"
```

Hecho con Tauri 2, React y Rust.

## Licencia

MIT, ver [LICENSE](LICENSE). PresentMon, incluido para medir fps, es de Intel bajo licencia MIT (`src-tauri/resources/presentmon/LICENSE.txt`). LarpCity y el mod co-op son proyectos aparte con sus propias condiciones.
