// English for the Photo Mode gallery (pages/Photos.tsx, photos.rs), the saves copied to a cloud
// folder (pages/SavesCloud.tsx, saves.rs), the mods' keys (pages/HotkeyClashes.tsx, tienda.rs) and
// the «PC listo» checks added to vodka_diag.rs.
export default {
  // Photos.tsx
  "fotos": "photos",
  "Fotos": "Photos",
  "Las fotos del modo foto de VODKA (0.7.7 o posterior), de todos tus ports y perfiles. Ocaso hace copias pequeñas para verlas aquí y nunca cambia las originales.":
    "The pictures from VODKA's photo mode (0.7.7 or later), from all your ports and profiles. Ocaso makes small copies to show them here and never changes the originals.",
  "sin ports con modo foto": "no ports with photo mode",
  "Añade un port en «ports». Las fotos se guardan en la carpeta screenshots de los datos de cada perfil.":
    "Add a port in “ports”. Photos are saved in the screenshots folder of each profile's data.",
  "{n} fotos": "{n} photos",
  "{size} en total": "{size} in total",
  "todos los ports": "all ports",
  "carpetas de capturas": "screenshot folders",
  "Foto del {date} en {port}": "Photo from {date} in {port}",
  "Archivo": "File",
  "Foto copiada: pégala donde quieras.": "Photo copied: paste it wherever you like.",
  "ver en la carpeta": "show in folder",
  "a la papelera": "to the Recycle Bin",
  "{name} irá a la papelera de reciclaje de Windows. Podrás recuperarla desde allí mientras no la vacíes.":
    "{name} will go to the Windows Recycle Bin. You can get it back from there until you empty it.",
  "¿Mandar la foto a la papelera?": "Send the photo to the Recycle Bin?",
  "mandar a la papelera": "send to the Recycle Bin",
  "Foto enviada a la papelera de reciclaje.": "Photo sent to the Recycle Bin.",
  "aún no hay fotos": "no photos yet",
  "Haz fotos con el modo foto de VODKA (0.7.7 o posterior) y aparecerán aquí. LarpCity no tiene modo foto.":
    "Take pictures with VODKA's photo mode (0.7.7 or later) and they will show up here. LarpCity has no photo mode.",
  "sin vista previa": "no preview",
  "ver {n} más": "show {n} more",

  // photos.rs
  "esa foto no es un PNG": "that photo isn't a PNG",
  "esa foto no está en una carpeta de capturas": "that photo isn't in a screenshots folder",
  "esa foto no está en una carpeta de capturas de tus ports": "that photo isn't in a screenshots folder of your ports",
  "la foto es demasiado grande para la vista previa: ábrela con el visor de Windows": "the photo is too big for the preview: open it with the Windows viewer",
  "la foto es demasiado grande para la vista previa": "the photo is too big for the preview",
  "la foto tiene un tamaño que no parece de una captura": "the photo has a size that doesn't look like a capture",
  "Windows no dejó copiar la foto al portapapeles": "Windows didn't let the photo be copied to the clipboard",
  "la foto no se ha mandado a la papelera": "the photo wasn't sent to the Recycle Bin",
  "la papelera solo está en Windows": "the Recycle Bin is only on Windows",
  "en modo consola no se abren otros programas; hazlo desde tu cuenta normal": "other programs don't open in console mode; do it from your normal account",
  "¿qué carpeta?": "which folder?",
  "esa carpeta no es de capturas": "that folder isn't a screenshots folder",

  // SavesCloud.tsx
  "copia en la nube": "cloud copy",
  "perfil de la nube": "cloud profile",
  "Cada copia de tus partidas (la de antes de jugar y las que hagas a mano) se copia también a una carpeta de OneDrive, Dropbox o Google Drive, y su programa la sube a internet. Así no las pierdes si se rompe el disco.":
    "Every backup of your saves (the one before playing and the ones you make yourself) is also copied to a OneDrive, Dropbox or Google Drive folder, and its app uploads it. That way you don't lose them if the drive breaks.",
  "No encuentro la carpeta {dir}: ¿se ha desconectado el disco o has cerrado sesión en la nube? Las copias se siguen haciendo en tu PC.":
    "I can't find the folder {dir}: was the drive disconnected or did you sign out of the cloud? Backups are still made on your PC.",
  "La última copia no llegó a la nube: {why}": "The last backup didn't reach the cloud: {why}",
  "Activada. Última copia en la nube: {name} ({when}).": "On. Last copy in the cloud: {name} ({when}).",
  "Activada. La próxima copia irá también a {dir}.": "On. The next backup will also go to {dir}.",
  "Carpeta de la nube": "Cloud folder",
  "Carpeta de la nube para las copias": "Cloud folder for the backups",
  "Encontradas en este PC: pulsa una para usarla.": "Found on this PC: press one to use it.",
  "No he encontrado OneDrive, Dropbox ni Google Drive: elige la carpeta a mano.": "I didn't find OneDrive, Dropbox or Google Drive: pick the folder yourself.",
  "elegir…": "choose…",
  "carpetas encontradas": "folders found",
  "Copias que se guardan en la nube": "Backups kept in the cloud",
  "Por perfil. Las más antiguas que puso Ocaso se borran de esa carpeta; lo demás que haya allí no se toca.":
    "Per profile. The oldest ones Ocaso put there are removed from that folder; nothing else in it is touched.",
  "activar": "turn on",
  "copiar ahora": "copy now",
  "desactivar": "turn off",
  "copias en la nube": "copies in the cloud",
  "Aún no hay copias de este perfil en la nube.": "There are no copies of this profile in the cloud yet.",
  "Cuando vuelva la carpeta verás aquí sus copias.": "When the folder is back you'll see its copies here.",
  "Listo: cada copia de tus partidas irá también a {dir}.": "Done: every backup of your saves will also go to {dir}.",
  "Copia en la nube apagada. Las copias que ya había allí siguen en su sitio.": "Cloud copy turned off. The copies already there stay where they are.",
  "Copiada a la nube: {name}.": "Copied to the cloud: {name}.",
  "Tus partidas actuales de este perfil se guardan antes en una copia, por si quieres volver. Si la nube aún está bajando el archivo, espera a que termine.":
    "Your current saves of this profile are backed up first, in case you want to go back. If the cloud is still downloading the file, wait until it finishes.",
  "¿Restaurar {when} desde la nube?": "Restore {when} from the cloud?",
  "Restaurado desde la nube. Tus partidas anteriores están en {where}.": "Restored from the cloud. Your previous saves are in {where}.",
  "antes de restaurar nube": "before restoring from the cloud",

  // saves.rs
  "copia sin nombre": "backup without a name",
  "la carpeta de la nube no está": "the cloud folder isn't there",
  "esa copia ya no está en la nube": "that copy isn't in the cloud any more",
  "esa copia no es de la carpeta de la nube de este perfil": "that copy isn't from this profile's cloud folder",
  "elige antes una carpeta de la nube": "choose a cloud folder first",
  "no hay partidas que copiar en este perfil": "there are no saves to copy in this profile",
  "la copia en la nube está apagada": "the cloud copy is off",
  "OneDrive (trabajo)": "OneDrive (work)",

  // HotkeyClashes.tsx
  "teclas de los mods": "mod keys",
  "Ninguna tecla repetida entre {port} y tus mods.": "No key shared between {port} and your mods.",
  "Tus mods de la tienda no usan teclas que Ocaso conozca.": "Your store mods don't use keys Ocaso knows about.",
  "Al pulsar estas teclas en la partida pasan dos cosas a la vez:": "Pressing these keys in the game does two things at once:",
  "{key}: {name} y {port} ({what})": "{key}: {name} and {port} ({what})",
  "{key}: {name} y {other}": "{key}: {name} and {other}",
  "todas las teclas": "all keys",
  "Tecla": "Key",
  "Qué hace": "What it does",
  "Tecla de la lista de logros (ahora {key})": "Achievements list key (now {key})",
  "{key} no la usa nada más aquí. F6 a F10 solas no valen: son del port y el mod las rechaza.":
    "Nothing else here uses {key}. F6 to F10 on their own don't work: the port uses them and the mod refuses them.",
  "usar {key}": "use {key}",
  "cambiar tecla": "change key",
  "Ocaso cambia «key» en el config.ini de SumoNoir Achievements de cada perfil ({n} archivos) y guarda antes una copia de cada uno. Hazlo con el juego cerrado.":
    "Ocaso changes “key” in SumoNoir Achievements' config.ini for every profile ({n} files) and backs up each one first. Do it with the game closed.",
  "¿Abrir la lista de logros con {key}?": "Open the achievements list with {key}?",

  // tienda.rs: what each port does with its keys
  "controles a pie mientras conduces": "on-foot controls while driving",
  "soltar o atrapar el ratón": "release or capture the mouse",
  "vista en primera persona": "first-person view",
  "centrado de la cámara del vehículo": "vehicle camera auto-centre",
  "panel de rendimiento": "performance overlay",
  "menú de ajustes": "settings menu",
  "descartar los avisos de rendimiento (desde VODKA 0.7.6)": "dismiss performance alerts (since VODKA 0.7.6)",
  "cambiar la tecla de un mod": "changing a mod's key",
  "SumoNoir Achievements no está instalado en este port": "SumoNoir Achievements isn't installed in this port",
  "esa tecla no la conozco: usa una como F12 o Ctrl+Mayús+L": "I don't know that key: use one like F12 or Ctrl+Shift+L",
  "Ocaso no sabe cambiar la tecla de ese mod: mira su página": "Ocaso doesn't know how to change that mod's key: check its page",
  "crear la carpeta del mod": "create the mod's folder",

  // vodka_diag.rs: «PC listo»
  "La programación de GPU acelerada por hardware (HAGS) está apagada en Windows: sin ella la generación de fotogramas de DLSS no funciona.":
    "Hardware-accelerated GPU scheduling (HAGS) is off in Windows: without it DLSS Frame Generation doesn't work.",
  "Si quieres generación de fotogramas, actívala en Configuración de Windows > Sistema > Pantalla > Gráficos > Configuración predeterminada de gráficos, y reinicia el PC.":
    "If you want frame generation, turn it on in Windows Settings > System > Display > Graphics > Default graphics settings, and restart the PC.",
  "Ocaso no cambia este ajuste por ti.": "Ocaso doesn't change this setting for you.",
  "Hace falta una NVIDIA RTX 20 o más nueva, o una Radeon RX 6000 o más nueva.": "You need an NVIDIA RTX 20 or newer, or a Radeon RX 6000 or newer.",
  "Libera espacio en ese disco: la caché de DirectStorage guarda hasta 8 GB de datos ya descomprimidos y siempre deja 4 GB libres.":
    "Free up space on that drive: the DirectStorage cache keeps up to 8 GB of already decompressed data and always leaves 4 GB free.",
  "Si las cargas van lentas, libera espacio en el disco de la caché.": "If loading is slow, free up space on the cache drive.",
};

export const TEMPLATES: [string, string][] = [
  // photos.rs
  ["Windows no pudo mandar la foto a la papelera (código {0})", "Windows couldn't send the photo to the Recycle Bin (code {0})"],
  ["la foto no es un PNG que se pueda leer ({0})", "the photo isn't a readable PNG ({0})"],
  ["leer la foto: {0}", "reading the photo: {0}"],
  ["abrir la foto: {0}", "opening the photo: {0}"],
  ["copiar la foto: {0}", "copying the photo: {0}"],
  ["preparar la vista previa: {0}", "preparing the preview: {0}"],
  ["abrir el explorador: {0}", "opening Explorer: {0}"],
  ["crear la carpeta de capturas: {0}", "creating the screenshots folder: {0}"],
  // saves.rs
  ["la carpeta de la nube no está ({0}): ¿se ha desconectado el disco o se ha cerrado sesión en la nube?", "the cloud folder isn't there ({0}): was the drive disconnected or did the cloud sign out?"],
  ["copiar a la nube: {0}", "copying to the cloud: {0}"],
  ["crear la carpeta en la nube: {0}", "creating the folder in the cloud: {0}"],
  ["crear la carpeta Ocaso en la nube: {0}", "creating the Ocaso folder in the cloud: {0}"],
  ["crear la carpeta de configuración: {0}", "creating the settings folder: {0}"],
  ["traer la copia de la nube (si la nube aún la está bajando, espera un poco): {0}", "bringing the copy from the cloud (if the cloud is still downloading it, wait a little): {0}"],
  ["no encuentro la carpeta {0}", "I can't find the folder {0}"],
  ["no se puede escribir en {0}: {1}", "{0} can't be written to: {1}"],
  // tienda.rs
  ["{0}: teclas no válidas", "{0}: invalid keys"],
  ["{0} Ojo, teclas repetidas: {1}. Puedes cambiar la suya en «teclas de los mods».", "{0} Heads up, keys used twice: {1}. You can change its key in “mod keys”."],
  ["{0} Ojo, teclas repetidas: {1}.", "{0} Heads up, keys used twice: {1}."],
  ["{0} sola no vale: el mod la reserva para su lista o para el port (F6 a F10). Usa otra, o combínala con Ctrl, Mayús o Alt", "{0} on its own doesn't work: the mod keeps it for its list or for the port (F6 to F10). Use another one, or combine it with Ctrl, Shift or Alt"],
  ["{0} ya la usa {1} ({2}): elige otra", "{1} already uses {0} ({2}): pick another one"],
  ["La lista de SumoNoir Achievements se abre ahora con {0}.", "The SumoNoir Achievements list now opens with {0}."],
  // vodka_diag.rs
  ["{0} no ofrece trazado de rayos por hardware (DirectX Raytracing): la iluminación de VODKA necesita DXR 1.1.", "{0} has no hardware ray tracing (DirectX Raytracing): VODKA's lighting needs DXR 1.1."],
  ["{0} solo llega a DXR {1}: la iluminación de VODKA necesita DXR 1.1.", "{0} only reaches DXR {1}: VODKA's lighting needs DXR 1.1."],
  ["Tu controlador de NVIDIA es el {0}: VODKA pide el {1} o más nuevo para DLSS 4 y la generación de fotogramas, y con él hay menos reinicios del controlador.", "Your NVIDIA driver is {0}: VODKA asks for {1} or newer for DLSS 4 and frame generation, and with it there are fewer driver resets."],
  ["El controlador de {0} es del {1} (hace {2} meses): VODKA recibe arreglos pensando en controladores recientes.", "The {0} driver is from {1} ({2} months ago): VODKA's fixes are made with recent drivers in mind."],
  ["El controlador de {0} es del {1}, de hace {2} meses: si notas fallos gráficos, actualízalo.", "The {0} driver is from {1}, {2} months ago: if you see graphics glitches, update it."],
  ["En el disco de la caché quedan {0} GB: VODKA deja de guardar su caché de DirectStorage con menos de 4 GB libres, y descomprime otra vez los archivos del juego en cada partida (cargas más lentas y tirones).", "There are {0} GB left on the cache drive: VODKA stops saving its DirectStorage cache with less than 4 GB free, and decompresses the game files again every session (slower loading and stutter)."],
  ["La caché de DirectStorage de VODKA (0.7.7 o posterior) guarda hasta 8 GB y siempre deja 4 GB libres: con {0} GB libres en ese disco no tiene sitio para llenarse del todo.", "VODKA's DirectStorage cache (0.7.7 or later) keeps up to 8 GB and always leaves 4 GB free: with {0} GB free on that drive it has no room to fill up completely."],
];
