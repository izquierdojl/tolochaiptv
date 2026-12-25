# Changelog

Todos los cambios relevantes de este proyecto se documentan en este archivo.

El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y el proyecto usa
[Versionado Semántico](https://semver.org/lang/es/).

## [Unreleased]

## [0.5.1] - 2026-12-25

### Added

- Botón «Desde el principio» al continuar un vídeo a medias, mientras tarda en cargar y si no se abre.
- Botón «⋮» en las filas de canales, con el menú que permite quitar la marca de visto o a medias. Ese
  menú funciona ahora también en la búsqueda.
- Durante la reproducción, «Información» muestra el programa en emisión, con su descripción, y el botón
  «Inf. técnica» para los datos de la señal. Sin guía, muestra estos directamente.
- La búsqueda de dispositivos indica qué comprobar si no encuentra ninguno.

### Changed

- En la guía, pulsar el programa en emisión abre su información, con «Ver canal», en lugar de reproducirlo
  directamente. Los textos largos se desplazan.
- Los saltos de más de un minuto van al fotograma clave más cercano, sin descargar lo intermedio.

### Fixed

- Una película o un episodio a medias no llegaba a abrirse si su servidor tardaba más de 10 segundos.
  Ahora dispone de un minuto, también al saltar y al reconectar. Los canales en directo no cambian.
- Un salto lento podía acabar descargando todo el vídeo hasta el punto elegido.
- Al cerrar la aplicación podía perderse el último cambio para los demás dispositivos, y al abrirla,
  un vídeo podía continuar en una posición antigua.
- Con la guía abierta sobre la lista, Intro u OK podía actuar sobre el canal de la lista que quedaba debajo.
- Cerrar la aplicación durante la reproducción podía terminar con un error («violación de segmento»).
- Pulsar la estrella de una fila con el ratón o el dedo reproducía el canal en lugar de marcarlo.

## [0.5.0] - 2026-12-23

### Added

- Guía de programación (XMLTV): programa en emisión en la lista y en la información, programación de
  un canal y parrilla de la carpeta (`G`, tecla Guía del mando o botón «Guía»). Desactivada de entrada
  en las listas que ya existían; se pregunta una sola vez. Antes de cambiar la base de datos se guarda
  una copia durante 30 días.
- Página «Acerca de», en Ajustes: versión, licencia, componentes de terceros y «Buscar
  actualizaciones», con las novedades de la versión nueva. En Android se descarga e instala desde la
  propia aplicación; en Linux y Windows se abre su página. El aviso al arrancar está desactivado de
  entrada.
- Compartir entre tus dispositivos, por tu red local y cifrado: listas, favoritos, grupos ocultos,
  historial, posiciones de los vídeos y pistas. Se unen con un código de 8 dígitos. Desactivado de
  entrada.
- Copia de seguridad: exportar e importar la configuración en un archivo protegido con contraseña,
  desde Ajustes o desde la pantalla de bienvenida.
- Android pide los permisos `REQUEST_INSTALL_PACKAGES`, para instalar esas versiones, y
  `CHANGE_WIFI_MULTICAST_STATE`, para encontrar tus dispositivos.

### Fixed

- La ventana lleva el icono de la aplicación; en Windows no aparecía en la barra de título.
- Android: la aplicación se muestra solo en horizontal; en vertical quedaban botones fuera de la
  pantalla.
- El formulario de lista se desplaza cuando no cabe, y el teclado en pantalla ya no tapa el campo en el
  que se escribe.

## [0.4.0] - 2026-12-23

**Atención: en películas y series cambian `↑`, `↓` y la rueda.** Ya no cambian de canal: `↑` y `↓`
abren la barra de desplazamiento y la rueda no hace nada. En los canales en directo todo sigue igual;
para cambiar de entrada en un vídeo quedan RePág, AvPág, CH+, CH− y los botones del panel.

### Added

- Películas y series (archivos mkv, mp4, avi… incluidos en las listas): barra de desplazamiento, saltos
  de 10 segundos que se aceleran al mantener la flecha y carga por delante en memoria.
- La posición se guarda y al volver se continúa en ella, con `Inicio` o «Desde el principio» para empezar
  de nuevo. Las listas muestran el porcentaje visto o «✓ Visto», y el menú permite marcar y desmarcar.
  Se guarda en la base de datos (migración 0003, sin perder datos).
- Al terminar un vídeo, «Ver de nuevo», «Volver» y, si sigue otro, cuenta atrás de 10 segundos para
  reproducirlo, con un máximo de tres seguidos sin intervención.

- La información (`I`) muestra también la resolución y la frecuencia de la pantalla, y el uso de procesador
  y de memoria del sistema. En Android el procesador no está disponible, porque el sistema no lo permite.

## [0.3.0] - 2026-12-22

Primera versión estable.

**Atención: dos teclas cambian de significado.** `F` pone la pantalla completa (antes marcaba
favoritos, que ahora es `B`) y, durante la reproducción, `S` abre los subtítulos (antes, Ajustes; fuera
del reproductor `S` sigue abriendo Ajustes).

### Added

- Retroceder y avanzar de 5 en 5 segundos dentro de un búfer en memoria de hasta 60 segundos, y pausa,
  que se reanuda sola cuando el búfer se llena.
- Lista de canales y carpetas sobre el vídeo (`C`), sin detenerlo.
- Elección de pista de audio (`A`) y de subtítulos (`S`), recordada por canal. Se guarda en la base de
  datos (migración 0002, sin perder datos).
- Información de la transmisión (`I`), silencio (`M`) y pantalla completa (`F`).
- Panel de reproducción en dos filas; tecla Reproducir/Pausa del mando en Android.
- El salvapantallas y el apagado de la pantalla no se activan mientras se reproduce un canal.
- El ratón se oculta tras 3 segundos quieto sobre el vídeo.
- `scripts/live-server.py` sirve la batería de prueba a velocidad real.

### Changed

- Nuevo emblema: una parabólica con ondas en la montaña y un sol que es también un globo, en lugar del
  símbolo de reproducción.
- El búfer tiene un límite fijo (48 MiB), por lo que un canal de mucho caudal ya no supera el
  presupuesto de memoria.

### Fixed

- Un canal ya no se queda en «Cargando…» ni se corta a los 10 segundos, ni deja así a los
  siguientes, tras cambiar de canal muy rápido, salir del reproductor nada más abrirlo o abrir
  una URL que devuelve otra lista M3U.

## [0.2.0] - 2026-12-22

### Added

- Android: las credenciales (usuario, contraseña o token de las listas) se guardan cifradas con una
  clave del Android Keystore, en lugar de en un archivo privado.
- Las credenciales que una versión anterior dejó en `secrets.json` pasan solas al almacén seguro del
  sistema (Android, Linux y Windows) cuando este responde; el archivo se borra solo si todas se
  han comprobado.
- Mensajes específicos cuando el certificado HTTPS de un servidor no es válido (caducado, de otro
  servidor, autofirmado o de una autoridad no reconocida); la aplicación no ofrece continuar.
- Diagnóstico: `--mem` (memoria propia cada 5 s, en Linux y Android) y `--video-sync` (modo de
  sincronización del vídeo; con `--fps` registra los contadores de temporización). Los nombres de
  los campos de las líneas de medida son estables dentro de una versión menor.
- `--display-fps` pasa a mpv la tasa de refresco de la pantalla para `--video-sync display-resample`;
  en Android se lee del sistema.
- Android: las opciones de diagnóstico se pasan con el extra `tolocha.args` del intent y los
  resultados salen por `logcat` (etiqueta `TolochaIPTV`).
- Android: el APK de lanzamiento se firma con la clave del proyecto (secretos de GitHub); sin la
  clave, o en un pull request, se construye el de depuración. `versionCode` crece con la versión.
- Guía para Android y Android TV (`docs/android.md`) y script que genera la batería de canales de
  prueba (`scripts/make-battery.sh`).

### Changed

- Android: solo se admiten dispositivos de 64 bits (ARM de 64 bits y x86_64). ARM de 32 bits queda
  descartado.
- Los informes de `--bench-startup` y `--bench-zap` también se registran con el prefijo `bench`.
- CI: las subidas a `dev` y los pull requests en borrador no ejecutan ningún workflow, y los pull
  requests que solo tocan documentación tampoco.
- CI: el fuzzing semanal dura 15 minutos en lugar de una hora.

### Fixed

- El botón «Añadir lista» de la gestión de listas abre el formulario aunque ya haya listas.
- `fuzz.yml` tenía `workflow_dispatch` dentro del bloque `concurrency` y GitHub lo rechazaba en cada
  push.

## [0.1.0] - 2026-12-21

### Added

- Listas M3U por URL o archivo, varias a la vez, con actualización manual, al arrancar o diaria, y
  copia guardada para usarlas sin conexión.
- Navegación por grupos, búsqueda tolerante a erratas, favoritos ordenables e historial.
- Reproducción con libmpv: zapping, número de canal, panel con estado, reconexión automática.
- Logotipos de canal con caché en disco.
- Ajustes de idioma (español e inglés), canal al arrancar y grupos ocultos.
- Manejo completo con ratón, teclado, táctil y cruceta.
- APK de depuración para Android (ARM de 64 bits y x86_64): importa listas por URL o con el selector
  de documentos, reproduce con decodificación por hardware cuando el dispositivo la ofrece y
  entiende las teclas de canal, buscar e información del mando. No funciona en sistemas de 32 bits.
- Credenciales en el almacén seguro del sistema (en Android, todavía en un fichero privado de la
  app) y fuera de los registros.
- Modos de diagnóstico `--fps`, `--bench-startup` y `--bench-zap`.
- Paquetes AppImage, Flatpak, `.deb`, `.rpm` e instalador `.msi` para Windows.
- Workspace de Cargo con los crates `tolocha-core`, `tolocha-store`, `tolocha-net`,
  `tolocha-player`, `tolocha-ui` y `tolocha-app`.
- Configuración de CI: formato, clippy, cargo-deny, tests, cobertura, fuzzing y benchmarks.
