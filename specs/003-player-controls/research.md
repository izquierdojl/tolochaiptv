# Research: Controles de reproducción y lista lateral de canales

Decisiones de la Fase 0. La numeración sigue a la de 002 (R-28).

Las medidas se tomaron el 2026-12-22 en el equipo de desarrollo (Linux, Wayland, mpv 0.40.0) con un
servidor local que emite MPEG-TS 1080p a 8 Mbit/s en tiempo real, sin admitir rangos, y con un HLS en
directo de segmentos de 4 s. Los paquetes llevan mpv 0.42.0: las pruebas automáticas de R-29 a R-32
deben pasar también con esa versión.

## R-29. Retroceder: la caché de mpv en memoria

- **Decision**: usar la caché del demuxer de mpv, con saltos relativos exactos (`seek ±5 relative+exact`).
  No se activa `force-seekable` ni la caché en disco.
- **Medido**: la transmisión no es posicionable (`seekable=no`), pero los saltos dentro de la caché
  funcionan en MPEG-TS y en HLS y tardan entre 22 y 48 ms (SC-004 pide menos de 500 ms).
- **Trampa medida**: un salto más allá del final o antes del inicio devuelve «success» y no hace nada.
  Por eso el salto se limita antes de enviarlo (R-31).
- **Medido al implementar**: con el búfer lleno, mpv descarta lo ya visto por fotogramas clave. Durante
  uno o dos segundos no ofrece ningún tramo posicionable, o este empieza por delante de la posición, y
  los saltos se pierden en silencio. El motor comprueba el destino y avisa con `JumpIgnored`.
- **Alternatives considered**: búfer propio que reemita la transmisión (duplica memoria y código);
  `force-seekable=yes` (puede provocar una reconexión al salirse de la caché).

## R-30. Tamaño del búfer: 48 MiB en total

- **Decision**: `demuxer-max-bytes=48MiB`, `demuxer-max-back-bytes=1MiB`, `demuxer-donate-buffer=yes` y
  `cache-secs=60` (antes 20). Lo que no usa la parte pendiente de ver lo aprovecha lo ya visto, así que
  hay un único límite y en pausa se descarta antes lo visto, como pide la especificación.
- **Medido**: con una lista de 50.000 canales, la aplicación ocupa 234,5 MB tras unos 45 s a 1080p y
  8 Mbit/s con la configuración actual. Descontado el búfer, quedan unos 188 MB. Con 48 MiB (50 MB) el
  total estimado es de 238 a 242 MB, por debajo de 250.
- **Hallazgo**: la configuración actual no fija límites y hereda los de mpv (150 MiB por delante y 50 MiB
  por detrás), por lo que un canal de mucho caudal puede superar ya hoy el presupuesto. Este cambio lo
  corrige.
- **Resultado**: a 8 Mbit/s caben unos 48 s, entre lo visto y lo pendiente; SC-004 pide 30. Los 60 s de
  FR-009 se alcanzan por debajo de unos 6,5 Mbit/s. La aplicación no ofrece más de 60 s aunque quepan.
- **Riesgo**: el margen es de unos 10 MB. Si la medida final (quickstart, paso 7) supera 250 MB, se
  reduce a 40 MiB, que aún da unos 40 s. En Android se mide en la caja.
- **Alternatives considered**: 64 MiB (rebasa el presupuesto); caché en disco (la excluye FR-012).

## R-31. Distancia al directo y límites de los saltos

- **Decision**: un módulo puro del núcleo, `timeshift`, lleva la cuenta del retraso: suma lo retrocedido
  y el tiempo en pausa, y resta lo avanzado. El motor publica cada 500 ms el inicio, la posición y el
  final del búfer, y con eso se limita cada salto.
- **Rationale**: el final del búfer no sirve como «directo»: al empezar ya hay entre 1 y 6 s por delante
  (más en HLS), que son el colchón contra los cortes. Avanzar solo hasta el retraso acumulado conserva
  ese colchón, y es una regla que se prueba sin mpv.
- **Alternatives considered**: usar el final de la caché como directo (mostraría un retraso falso al
  empezar y al «volver al directo» dejaría el vídeo sin colchón).

## R-32. Pausa y reanudación automática

- **Decision**: propiedad `pause`. El motor observa `demuxer-cache-idle`; si el canal está en pausa, la
  caché deja de leer y no ha llegado al final de la transmisión, publica `BufferFull` y la sesión reanuda.
- **Medido**: en pausa, la caché siguió llenándose y `demuxer-cache-idle` pasó a verdadero al llegar al
  límite (24,5 s con un límite de prueba de 24 MiB). Al reanudar, el vídeo sigue donde estaba.
- **Corte de red en pausa**: la caché también se detiene, pero con `eof=yes`; en ese caso no se reanuda.
  Al agotarse el búfer llega `EndFile` y actúa la reconexión de 001, que vuelve al directo.

## R-33. Cambio de pista de audio

- **Decision**: fijar `aid` y después ejecutar `drop-buffers`; el retraso vuelve a cero y se reanuda si
  estaba en pausa.
- **Medido**: mpv solo guarda en la caché los paquetes de la pista activa. Al cambiar, el tramo
  posicionable se vacía y el sonido tarda lo que quede por delante: 1,9 s en directo, y habría silencio
  durante todo el retraso si se ha retrocedido. Con `drop-buffers` tarda 0,43 s (SC-006 pide menos de 1).
- **Consecuencia visible**: cambiar de audio lleva al directo y vacía el búfer. No reabre la conexión, así
  que el canal no se reinicia. Se ha añadido a FR-017.
- **Alternatives considered**: demultiplexar todas las pistas a la vez con `lavfi-complex` (decodifica
  todo y complica el audio); reabrir el canal con otra pista (más lento y es un reinicio).

## R-34. Subtítulos

- **Decision**: `sid=no` por defecto en cada canal y `sid=N` al elegir. No hace falta `drop-buffers`.
- **Medido**: activar una pista no invalida el búfer; los subtítulos aparecen con los datos que llegan
  desde ese momento.
- **Formatos**: se ofrecen los que mpv decodifica con las bibliotecas empaquetadas: DVB (imagen), WebVTT,
  SRT, ASS y CEA-608/708. El teletexto necesita `libzvbi`, que no se empaqueta en Android ni en Flatpak:
  sus pistas no se ofrecen (caso límite de la especificación).
- **Pendiente de comprobar al implementar**: DVB sobre MPEG-TS (la prueba usó SRT en Matroska, porque
  FFmpeg no genera DVB a partir de texto) y las fuentes de los subtítulos de texto en Android, donde
  libass depende de fontconfig. Si no encuentra fuentes, se le indica la carpeta de fuentes del sistema
  mediante un `fonts.conf` propio; `sub-fonts-dir` se descarta porque carga la carpeta entera en memoria.
- **Alternatives considered**: empaquetar `libzvbi` (dependencia nueva sin petición expresa).

## R-35. Recordar las pistas por canal

- **Decision**: tabla nueva `track_choices` en SQLite (migración 0002), con clave de lista y `ChannelKey`,
  como `favorites`. Se guarda idioma, título y orden de la pista de audio y de la de subtítulos.
- **Aplicación**: el audio recordado se pasa al abrir (`alang` si tiene idioma, `aid` si solo tiene orden),
  para no cambiar después de empezar. Cuando llega la lista de pistas se comprueba: si la activa no
  corresponde y la recordada existe, se cambia; si no existe, `aid=auto`. Los subtítulos se activan al
  llegar la lista de pistas, sin coste.
- **Opciones por canal**: `aid`, `sid` y `alang` se pasan como opciones de `loadfile`, no como propiedades
  globales, para que no pasen de un canal a otro.
- **Versionado**: añadir una tabla no rompe los datos existentes; corresponde a una versión menor (0.3.0).

## R-36. Silencio

- **Decision**: propiedad `mute`, que persiste entre canales dentro del mismo proceso. El estado lo lleva
  la aplicación, no se guarda en disco y empieza desactivado (FR-014).

## R-37. Información de la reproducción

- **Decision**: el motor publica `Stats` cada 500 ms solo mientras la información está visible. Los datos
  se leen en el hilo de eventos de mpv, nunca en el de la interfaz.
- **Medido**: `video-bitrate` y `audio-bitrate` no dan valor en MPEG-TS en directo; `cache-speed` sí
  (978 kB/s para 8 Mbit/s). El caudal mostrado es la velocidad de recepción y se etiqueta así. Lo que
  mpv no da se muestra como «No disponible».

### Datos del equipo (FR-035)

- **Decision**: un hilo propio los lee cada segundo mientras la información está visible.
  - Pantalla: `winit` en Linux y Windows (función `unstable-winit-030` de Slint, por lo que Slint queda
    fijado a `~1.19`); `Display.getMode()` en Android.
  - Procesador: diferencia entre dos lecturas de `/proc/stat` (Linux) o `GetSystemTimes` (Windows).
  - Memoria: `MemTotal - MemAvailable` de `/proc/meminfo` (Linux y Android) o `GlobalMemoryStatusEx`.
- **Límite**: Android 8 y posteriores no dejan leer `/proc/stat`: el procesador sale «No disponible».

## R-38. Lista lateral: el mismo controlador que la pantalla principal

- **Decision**: reutilizar `Browse` con un modo lateral de una sola columna (carpetas o canales, sin barra
  superior ni «Continuar») y un componente nuevo, `SidePanel`, que dibuja los modelos ya existentes de
  `BrowseBridge`.
- **Rationale**: carpetas especiales, grupos ocultos, favoritos, logos, filas virtualizadas y
  actualización de listas ya funcionan ahí. No duplica modelos en memoria, y al salir la pantalla
  principal ya está en el canal y la carpeta correctos (FR-026).
- **Detalle**: el reproductor guarda la instantánea con la que empezó. Al activar un canal en el lateral
  toma la de `Browse`, porque los índices pueden haber cambiado tras una actualización.
- **Alternatives considered**: segundo controlador con sus modelos (más memoria y dos comportamientos que
  mantener); encoger el vídeo (descartado en la aclaración).

## R-39. Teclas según el contexto

- **Decision**: tres contextos de entrada nuevos además de los actuales: `Panel` (panel enfocado),
  `SideList` y `TrackMenu`. `map_key` sigue siendo la única tabla de teclas.
- **Rationale**: la misma tecla cambia de significado (`←`, `↑`, Espacio, `S`), y hoy el contexto
  `Playback` mezcla vídeo y botones. Tabla completa en [contracts/input-actions.md](./contracts/input-actions.md).
- **Mando**: se añaden a `remote_keys` las teclas de Android `MEDIA_PLAY_PAUSE`, `MEDIA_PLAY` y
  `MEDIA_PAUSE`, traducidas a la tecla Pausa. Espacio no sirve, porque activa el elemento enfocado.

## R-41. Evitar el salvapantallas

- **Decision**: la sesión del núcleo dice si hace falta la pantalla (`needs_screen`) y `platform` lo pide:
  - Linux: `org.freedesktop.ScreenSaver.Inhibit` por D-Bus y, si no está (Flatpak), el portal
    `org.freedesktop.portal.Inhibit`. En un hilo propio; cerrar la conexión libera el bloqueo.
  - Windows: `SetThreadExecutionState` con `ES_DISPLAY_REQUIRED`, siempre desde el hilo de la interfaz.
  - Android: `FLAG_KEEP_SCREEN_ON` en la ventana.
- **Rationale**: mpv no puede hacerlo, porque dibuja en nuestra ventana y no crea la suya. Si la aplicación
  falla, el sistema libera el bloqueo solo.
- **Límite**: los compositores de Wayland sin ninguno de los dos servicios (por ejemplo, Sway) no se cubren.

## R-42. Ocultar el ratón

- **Decision**: un temporizador en la ventana raíz marca el ratón como quieto y la zona del vídeo cambia su
  `mouse-cursor` a `none`. Slint solo aplica el cursor al recibir un evento de ratón, así que se le reenvía
  la última posición; ese evento se marca para que no abra el panel.
- **Rationale**: al ser el cursor de la zona de vídeo, los botones y las listas conservan el suyo.

## R-40. Dependencias

- **Decision**: ninguna dependencia nueva en el árbol. `dbus` pasa a usarse directamente en Linux, pero ya
  se compilaba para el llavero del sistema (R-41). Leer `demuxer-cache-state` y `track-list` exige recorrer nodos
  de mpv: se amplía `mpv/ffi.rs`, que ya lo hace para `playlist_entry_id`.
