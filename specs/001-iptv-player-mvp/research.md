# Investigación (Fase 0): TolochaIPTV MVP

**Fecha**: 2026-12-20 · **Plan**: [plan.md](./plan.md)

Versiones y comportamiento verificados en crates.io, docs.rs, la documentación oficial y los
repositorios de cada proyecto en la fecha indicada. Los puntos marcados como **(spike)** se deben
confirmar con un prototipo en la primera fase de implementación antes de construir encima.

## R-01 Toolchain y licencia del proyecto

- **Decisión**: Rust estable 1.100.1, edición 2024, `rust-version = "1.95"` en el workspace,
  fijado con `rust-toolchain.toml`. Licencia del proyecto: **GPL-3.0-or-later**, con el texto
  íntegro en `LICENSE`.
- **Justificación**: 1.95 es la MSRV de Slint 1.19.1, la más alta de las dependencias (rusqlite
  0.44 pide 1.89 y criterion 0.8 pide 1.86). La GPLv3 es compatible con Slint (GPL-3.0-only) y con
  las compilaciones GPL de mpv y FFmpeg (R-14), sin compilaciones LGPL a medida.
- **Alternativas**: licencia gratuita de Slint (Royalty-free 2.0). Se descarta porque excluye los
  "sistemas embebidos": una TV box es una zona gris y además exige atribución.

## R-02 Interfaz: Slint 1.19 con vídeo debajo

- **Decisión**: Slint 1.19.x. El vídeo se dibuja con `Window::set_rendering_notifier` en
  `RenderingState::BeforeRendering`, sobre el framebuffer por defecto y con el contexto OpenGL que
  da `GraphicsAPI::NativeOpenGL`. El contexto de render de mpv se crea en `RenderingSetup` y se
  destruye en `RenderingTeardown`; en Android se recrea en cada pausa o reanudación. La ventana y
  los rectángulos de pantalla completa del reproductor son transparentes.
- **Renderizadores**: FemtoVG (OpenGL) en Linux y Windows: viene por defecto, pesa poco y es el del
  ejemplo oficial `opengl_underlay`. Skia (OpenGL ES) en Android, que es el único que admite el
  backend `android-activity`; se activa con `renderer-skia-opengl` y se fuerza GLES con
  `BackendSelector::require_opengl_es()`.
- **Hilos**: la retrollamada de actualización de mpv llega en un hilo de mpv. Pasa al bucle de
  eventos con `slint::invoke_from_event_loop` y pide `window().request_redraw()`.
- **Riesgos (spike S-1)**: mpv y Skia modifican el estado de OpenGL, así que hay que guardarlo y
  restaurarlo alrededor de `mpv_render_context_render`. Hay que verificar la transparencia en X11,
  Wayland y Android.
- **Alternativas**: superponer una ventana o superficie nativa de vídeo bajo la interfaz. Se
  descarta porque complica Wayland y Android y duplica el código de plataforma. egui o iced: peor
  soporte de Android y de foco.

## R-03 Listas virtualizadas, foco y teclas de mando

- **Decisión**:
  - `ListView` de Slint (solo instancia las filas visibles) sobre un `Model` propio respaldado por
    el `Arc<PlaylistSnapshot>`, sin copiar 50.000 filas.
  - Desplazamiento con `ensure-row-visible` (1.19).
  - **Navegación espacial propia** en `tolocha-ui::focus`: Slint solo trae navegación con Tab. Un
    `FocusScope` raíz recibe las teclas, las traduce a `Action` ([input-actions.md](./contracts/input-actions.md))
    y un gestor de foco en Rust decide el siguiente elemento.
  - El foco se dibuja con estado propio (tokens de [identidad visual](../../docs/identidad-visual.md)).
- **Android**: el D-pad llega como flechas, Centro/Enter como `Return`, Atrás como `Back` y Menú
  como `Menu`. Slint **descarta** Canal+/Canal-, Info, Buscar y las teclas multimedia. Se capturan
  con el gancho de eventos de `android-activity` (`slint::android::init_with_event_listener`) en el
  módulo de plataforma y se inyectan como `Action`.
- **Teclado en pantalla (Android TV)**: al enfocar un `TextInput`, el backend Android de Slint
  debe pedir el teclado del sistema. Como no está verificado, se comprueba en el spike S-4. Si no
  funciona, se usa un teclado en pantalla propio navegable con D-pad
  (`crates/tolocha-ui/ui/components/osk.slint`), que solo se muestra en la disposición TV.
- **Alternativas**: `slint-spatial-focus`. Se descarta porque está abandonado (fijado a Slint 1.9).

## R-04 Motor: libmpv vía `libmpv2`

- **Decisión**: crate `libmpv2` 7.0.x (mantenido, expone la render API OpenGL: contexto de render,
  FBO, retrollamada de actualización y `report_swap`). Se requiere mpv ≥ 0.38 en el sistema
  (`deinterlace=auto`). Todo el código que toca libmpv vive en `tolocha-player::mpv`, el único
  módulo con `unsafe` del crate (FFI y `get_proc_address`), con cada bloque documentado (principio
  II).
- **Opciones de mpv**:

| Opción | Valor | Motivo |
|---|---|---|
| `vo` | `libmpv` | Render API |
| `hwdec` | `auto-safe` (escritorio); `mediacodec,mediacodec-copy` (Android) | FR-022. En Linux, pasar `X11_DISPLAY`/`WL_DISPLAY` al contexto de render para vaapi sin copia |
| `video-sync` | `audio` (por defecto) | Ver nota |
| `deinterlace` | `auto` | Desentrelaza con bwdif solo el contenido entrelazado (50i) |
| `cache` / `cache-secs` | `yes` / `20` | Colchón para directo |
| `cache-pause-initial` | `no` | No esperar a llenar la caché: zapping rápido |
| `demuxer-readahead-secs` | `5` | |
| `demuxer-lavf-probesize` / `demuxer-lavf-analyzeduration` | `524288` / `1.0` | Reduce el sondeo inicial de MPEG-TS/HLS (SC-004) |
| `hls-bitrate` | `max` | Calidad máxima disponible |
| `network-timeout` | `10` | Alineado con FR-019 |
| `stream-lavf-o` | `reconnect=1,reconnect_streamed=1,reconnect_delay_max=4` | Primer nivel de reconexión |
| `user-agent` / `referrer` | por petición (opciones locales de `loadfile`) | FR-022b |
| `ytdl` / `load-scripts` / `osc` / `input-default-bindings` | `no` | Sin red ni scripts ajenos; la interfaz es nuestra |

- **Nota sobre `video-sync=display-resample`**: con la render API, mpv no conoce la frecuencia de
  la pantalla y exige `report_swap` en cada fotograma, además de `display-fps-override`. Se deja
  como **mejora condicionada al spike S-2**: si el spike demuestra reproducción estable a
  50 y 60 Hz, se activa. El MVP arranca con `audio`.
- **Primer fotograma (SC-004)**: no hay un evento de "fotograma mostrado". Se mide desde `loadfile`
  hasta el primer `render` y `swap` tras `MPV_EVENT_PLAYBACK_RESTART`, en el hilo de render.
- **Estado**: se observan `core-idle`, `paused-for-cache`, `demuxer-cache-state`, `video-params`
  y `hwdec-current`; `END_FILE` con `error` se traduce a `EngineError`.
- **Riesgo (spike S-3)**: `mediacodec` sin copia dentro de un contexto EGL ajeno no está
  confirmado; `mediacodec-copy` es la alternativa segura.
- **Alternativas**: GStreamer (más pesado y peor en Android), FFmpeg directo (habría que escribir
  el reproductor), ExoPlayer en Android (rompe la paridad funcional y la arquitectura común).

## R-05 Red: `ureq` 3 sin runtime asíncrono

- **Decisión**: `ureq` 3.6 en un crate `tolocha-net` que implementa `Fetcher`. Las descargas se
  hacen en hilos de trabajo con lectura en streaming (`body_mut().as_reader()`), y el parser
  consume los bloques a medida que llegan. Tiempos (todos explícitos, porque `ureq` no fija
  ninguno por defecto):

| Recurso | Conexión | Entre lecturas | Total |
|---|---|---|---|
| Lista | 10 s | 20 s | 120 s |
| Logo | 5 s | 5 s | 10 s |

  Reintentos de lista: 2, con esperas de 1 y 3 s, solo ante errores transitorios. Logos: sin
  reintento, y se marcan como fallidos durante 24 h. Concurrencia de logos: 4 descargas, con
  prioridad para las filas visibles.
- **TLS**: rustls. Verificador de plataforma en Linux y Windows; `webpki-roots` en Android, sin
  código Java. El proveedor criptográfico por defecto, `aws-lc-rs`, se valida con el NDK en el
  spike S-4; si da problemas, se usa `ring`. Los streams no pasan por aquí: los descarga mpv con su
  propia pila TLS.
- **Alternativas**: `reqwest` con `tokio`. Se descarta porque añade un runtime asíncrono y entre 3
  y 5 veces más dependencias sin beneficio (principio VIII).

## R-06 Persistencia: SQLite

- **Decisión**: `rusqlite` 0.44 con `bundled` (SQLite 3.55), en un único hilo propietario de la
  conexión dentro de `tolocha-store`. Pragmas: `journal_mode=WAL`, `synchronous=NORMAL`,
  `temp_store=MEMORY` (Android no tiene `/tmp`) y `foreign_keys=ON`. Base de datos en el
  directorio de datos privado de la aplicación.
- **Alternativas**: `sled` o archivos JSON. Se descartan: sin transacciones fiables, o lentos con
  muchos datos.

## R-07 Caché binaria del snapshot (arranque < 1 s)

- **Decisión**: `postcard` 1.2 (formato estable y documentado, sin `unsafe` propio). Archivo
  `snapshots/<id>.bin` = cabecera (`TOLO`, versión de formato, longitud, huella BLAKE3 de la carga útil, R-19) + carga
  útil. Si la versión o la huella no cuadran, se descarta y se vuelve a parsear desde el origen. Se
  escribe en un archivo temporal y se renombra de forma atómica.
- **Arranque**: ajustes y listas desde SQLite → lectura y decodificación del snapshot de la lista
  activa → primer grupo en pantalla. El índice de búsqueda y la conciliación se construyen después,
  en segundo plano. Presupuesto estimado para 50.000 canales: unos 8–12 MB y decodificación por
  debajo de 150 ms (a medir con criterion).
- **Plan B**: `rkyv` 0.8 (acceso sin copia validado) si postcard no cumple el presupuesto en la TV
  box de referencia.
- **Alternativas**: `bincode`. Se descarta: el proyecto está abandonado y la 3.0 es una versión
  vacía con aviso RUSTSEC-2025-0141. Leer los canales desde SQLite: más lento y con más memoria
  temporal.

## R-08 Normalización y búsqueda

- **Decisión**: `unicode-normalization` (NFKD y filtrado de marcas combinantes) y minúsculas con
  `char::to_lowercase`. Al construir el snapshot se precalculan los tokens normalizados de cada
  nombre en un búfer contiguo. Consulta:
  1. Coincidencia de prefijo o subcadena sobre los tokens.
  2. Distancia de edición OSA (Damerau restringida) **acotada y propia** (unas 50 líneas, por
     bandas con salida temprana): k=1 desde 4 caracteres y k=2 desde 8, filtrando antes por
     longitud del token (±k).

  La búsqueda corre en un hilo de trabajo y cada pulsación cancela la consulta anterior.
- **Alternativas**: `nucleo` (subsecuencias, sin tolerancia a erratas), `strsim` (sin cota),
  `triple_accel` (abandonado).

## R-09 Codificaciones

- **Decisión**: `encoding_rs`. Si una línea no es UTF-8 válido, se decodifica como Windows-1252
  (que, según WHATWG, cubre Latin-1).

## R-10 Secretos

- **Decisión**: `keyring-core` 1.1 con un almacén por plataforma:
  `dbus-secret-service-keyring-store` (Linux, síncrono), `windows-native-keyring-store` y
  `android-native-keyring-store` 2.0 (cifrado con Android Keystore). En Linux, si crear el almacén
  o la sonda inicial devuelven `PlatformFailure` o `NoStorageAccess`, se usa `OwnerOnlyFile`:
  `secrets.json` con permisos `0600` en el directorio de datos y aviso único (FR-046, SC-012).
- **Cifrado del transporte**: `dbus-secret-service-keyring-store` exige elegir backend de cifrado
  de la sesión con el servicio de secretos; se usa `crypto-rust` (Rust puro, sin OpenSSL del
  sistema). La conexión al bus tiene un límite de 3 s (`connect-timeout`) para no bloquear el
  arranque.
- **Una sola pila D-Bus en Linux**: este almacén usa la libdbus del sistema (crate `dbus`), y el
  selector de archivos (`rfd`, R-18) también: su backend de portal carga libdbus en tiempo de
  ejecución con su propia FFI, sin `zbus` ni GTK. Se verificó en el código fuente de `rfd` 0.18.0
  (`backend/xdg_desktop_portal/portal/libdbus.rs`).
- **Alternativas**: `keyring` 4 (envoltorio que arrastra todos los almacenes), `zbus` (asíncrono
  por debajo).

## R-11 Internacionalización

- **Decisión**: `@tr()` de Slint con **traducciones empaquetadas**
  (`CompilerConfiguration::with_bundled_translations`, archivos `.po` en `crates/tolocha-ui/i18n/`).
  Cambio en caliente con `slint::select_bundled_translation("es"|"en")`. Los textos que vienen de
  Rust (errores) usan las mismas claves.
- **Alternativas**: `gettext` del sistema. Se descarta porque en Android es incómodo.

## R-12 Registros y redacción

- **Decisión**: `log` con un registrador propio mínimo a stderr y archivo rotativo de 1 MB en
  escritorio, y `android_logger` en Android. Las URLs solo se registran a través de `RedactedUrl`,
  que elimina userinfo, consulta y fragmento y enmascara los segmentos de ruta de tipo credencial
  (por ejemplo `/live/<usuario>/<clave>/…`). Los errores de `ureq` y mpv se envuelven antes de
  registrarse. Un test captura todos los registros de un escenario completo y busca las
  credenciales de prueba (SC-011).
- **Alternativas**: `tracing`. Se descarta porque ocupa más y no hace falta.

## R-13 Calidad y CI

- **Decisión**:

| Herramienta | Versión | Uso |
|---|---|---|
| `proptest` | 1.12 | Propiedades del parser, normalización, `ChannelKey`, búsqueda |
| `cargo-fuzz` | 0.13 (nightly, job separado) | Fuzzing del parser: en cada PR 5 minutos; programado cada noche 1 hora |
| `criterion` | 0.8 | Benchmarks de los presupuestos (parseo de 50k, decodificación del snapshot, consulta de búsqueda, conciliación) |
| `tools/bench_gate.py` | — | Puerta de regresión al 110 %: base y cambio medidos en el mismo job. Sustituye a `github-action-benchmark` contra resultados guardados, que daba falsos positivos entre runners |
| `cargo-llvm-cov` | 0.9 | Cobertura de `tolocha-core` y `tolocha-store` ≥ 85 % |
| `cargo-deny` | — | Licencias (lista compatible con GPLv3) y avisos de seguridad |

- Los tiempos de extremo a extremo (arranque, zapping, memoria, fps) se miden en el equipo de
  referencia con el modo de diagnóstico de la aplicación (`--bench-startup`, `--bench-zap`), que
  vuelca métricas en JSON; ver [quickstart.md](./quickstart.md).

## R-14 Android

- **Decisión**:
  - **Compilación**: `cargo-ndk` 4.1 + proyecto Gradle en `platform/android/` (subclase de
  NativeActivity `TolochaActivity` para recibir el resultado del selector de archivos, R-18;
    `cdylib` con `android_main`, feature `backend-android-activity-06`), API mínima 26.
  - **ABIs**: `arm64-v8a`, `armeabi-v7a` (muchas TV box económicas usan sistema de 32 bits) y
    `x86_64` (emulador).
  - **Manifiesto**: `LEANBACK_LAUNCHER`, `android:banner` (del emblema), `uses-feature` leanback y
    touchscreen con `required="false"`.
  - **libmpv y FFmpeg**: compilados con los buildscripts de mpv-android (NDK r30, FFmpeg n9.1),
    configuración GPL por defecto, compatible con la licencia del proyecto. Los `.so` se generan en
    CI y se guardan en caché por versión; no se versionan en el repositorio.
- **Alternativas**: `xbuild` y `cargo-apk`. Se descartan porque están abandonados.

## R-15 Linux y Windows

- **Decisión**:
  - **Flatpak**: runtime freedesktop 25.08 con la extensión `codecs-extra` (H.264/HEVC); mpv,
    libplacebo y libass como módulos (siguiendo `io.mpv.Mpv`/shared-modules); `--device=dri` para
    vaapi.
  - **AppImage**: incluye libmpv y FFmpeg, y excluye libGL, libEGL y los controladores de VA y
    NVIDIA.
  - **Windows** (secundaria): libmpv de las compilaciones oficiales de mpv para Windows, enlazada
    dinámicamente; CI compila y pasa los tests, pero no bloquea entregas.

## R-16 Concurrencia

- **Decisión**: hilos de `std` y `std::sync::mpsc`, más `slint::invoke_from_event_loop` para volver
  al hilo de UI. Sin `crossbeam` salvo que se necesite `select!`.

## R-17 Tipografía

- **Decisión**: fuentes del sistema a través de Slint (fontique), sin fuentes incrustadas, como
  indica [la identidad visual](../../docs/identidad-visual.md). Si en Android hay problemas de
  cobertura de glifos, se revisará incluyendo una fuente; añadirla requiere justificación
  (principio VIII).

## R-18 Selector de archivos locales

- **Decisión**:
  - **Linux y Windows**: `rfd` 0.18 (MIT) con la feature `xdg-portal` en Linux (portal de
    escritorio de freedesktop: funciona en X11, Wayland y Flatpak sin enlazar GTK ni `zbus`;
    carga libdbus en tiempo de ejecución, la misma biblioteca que usa R-10) y el diálogo
    nativo en Windows. Devuelve una ruta, y la lista guarda una **referencia** al archivo
    (`PlaylistSource::File`), que se vuelve a leer al actualizar.
  - **Android**: Storage Access Framework (`ACTION_OPEN_DOCUMENT`, tipos `audio/x-mpegurl`,
    `application/vnd.apple.mpegurl`, `application/x-mpegurl` y `*/*` como alternativa). SAF
    devuelve URIs `content://`, no rutas. Por eso `TolochaActivity` (subclase Kotlin de
    NativeActivity) recibe el resultado, **copia** el contenido a `files/imports/<id>.m3u` y
    avisa a Rust por JNI con el crate `jni` 0.22 (MIT/Apache-2.0). La lista se guarda como
    `PlaylistSource::ImportedFile`: actualizarla vuelve a leer la copia, y editar el origen abre de
    nuevo el selector y reemplaza la copia.
- **Justificación**: los permisos persistentes de URI de SAF dependen del proveedor y pueden
  revocarse. La copia privada garantiza el funcionamiento sin conexión (FR-043) y cumple las
  restricciones de almacenamiento de Android 10+.
- **Alternativas**: un campo de texto con la ruta. Se descarta porque no es usable con mando ni
  en Android. Diálogos GTK con `rfd`: arrastran GTK y fallan en Flatpak sin portal.
  `ndk-context` + `jni` desde Rust sin Kotlin: NativeActivity no expone `onActivityResult`.

## R-19 Huellas e integridad

- **Decisión**: `blake3` 1.8 (CC0-1.0 / Apache-2.0) para tres usos:
  - la huella del contenido descargado (`Playlist.content_hash`), para omitir el reprocesado si no
    cambia;
  - la huella de la URL del logo (`LogoCacheEntry.url_hash`), que da el nombre del archivo y
    evita guardar la URL en claro;
  - la integridad de los snapshots (R-07).

  Una sola dependencia sustituye a CRC32 y a un hash criptográfico por separado.
- **Alternativas**: `crc32fast` + `sha2`: dos dependencias. `DefaultHasher` de std: 64 bits y sin
  estabilidad garantizada entre versiones de Rust.

## R-20 Logos sin decodificación propia

- **Decisión**: no se añade un crate de imágenes. Se guardan los bytes originales del logo tal
  como llegan, con un **máximo de 512 KB**; uno mayor se rechaza y se marca como fallido. Slint
  decodifica y escala al dibujar (`slint::Image::load_from_path`), y solo para las filas visibles
  gracias a la virtualización. Un formato que Slint no pueda decodificar se trata como logo roto y
  se muestra el monograma.
- **Alternativas**: el crate `image` para redimensionar al guardar. Ahorraría memoria de
  decodificación, pero añade una dependencia grande. Se revisará si las medidas de memoria
  (SC-007) lo exigen.

## R-21 Idioma del sistema

- **Decisión**:
  - **Linux y Windows**: `sys-locale` 0.3 (MIT/Apache-2.0; solo depende de `libc`).
  - **Android**: el idioma de la configuración de la actividad (`AndroidApp::config().language()`
    de `android-activity`, sin dependencias nuevas). Refleja también el idioma por aplicación de
    Android 13+, que `sys-locale` no ve porque lee propiedades del sistema.
  - Se toma el código de idioma (`es`, `en`); cualquier otro da `En` (FR-036).
- **Alternativas**: leer `LANG`/`LC_ALL` a mano (no cubre Windows); JNI a `Locale.getDefault()`
  (código Java innecesario).

## Spikes obligatorios antes de construir encima

| ID | Qué se valida | Criterio de éxito | Plataforma |
|---|---|---|---|
| S-1 | mpv dibujado bajo Slint con interfaz semitransparente encima | 60 fps de interfaz con vídeo 1080p; sin artefactos de estado GL | Linux X11, Linux Wayland, Android TV |
| S-2 | `video-sync=display-resample` con `report_swap` | Sin saltos ni desincronización en 30 min a 50 y 60 Hz | Linux |
| S-3 | `hwdec=mediacodec` sin copia en el contexto EGL de Slint/Skia | `hwdec-current=mediacodec`; si no, `mediacodec-copy` dentro del presupuesto de memoria | Android TV box 2 GB |
| S-4 | Compilación cruzada de `ureq`/rustls (`aws-lc-rs`), `keyring` y `blake3` con el NDK; importación por SAF con `TolochaActivity` y JNI | APK que importa un archivo con el selector, descarga una lista HTTPS, guarda un secreto y abre el teclado del sistema al enfocar un campo de texto (si no lo abre, se adopta el teclado propio de R-03) | Android TV |

### Resultados (2026-12-20)

- **S-1, Linux (parcial)**: validado sobre la propia aplicación, sin ejemplo desechable, en KDE
  Plasma con XWayland (X11) y Wayland nativo, con el renderizador FemtoVG. El vídeo se dibuja en
  `BeforeRendering` sobre el framebuffer que Slint deja enlazado; la interfaz semitransparente se
  compone encima sin artefactos. Se guarda y restaura el estado GL alrededor de
  `mpv_render_context_render`. Primer fotograma en 50–190 ms con MPEG-TS y HLS locales 720p;
  `hwdec-current=vaapi-copy` en Wayland. Captura de comprobación: `TOLOCHA_VIDEO_CAPTURE` (solo
  en compilaciones de depuración). **Hallazgo**: si el primer `loadfile` llega antes de crear el
  contexto de render, mpv inicializa `vo=libmpv` sin contexto y reproduce sin imagen; la capa de
  vídeo retiene el arranque hasta `RenderingSetup` (`VideoLayer::when_ready`). Pendiente: medir
  60 fps de interfaz con 1080p y la plataforma Android TV.

### Resultados (2026-12-21, versión 0.1.0)

- **S-1, Android (emulador x86_64, Android 37)**: el vídeo se dibuja con libmpv bajo la
  interfaz de Slint (renderizador Skia con GLES) y los paneles semitransparentes se componen encima
  sin artefactos. 720p con `hwdec=mediacodec-copy`; primer fotograma entre 0,7 y 2,6 s (emulador,
  decodificación por software). **S-1 se da por cumplido en cuanto a viabilidad**; los 60 fps con
  1080p y Android TV real quedan para la especificación 002.
- **S-4, Android**: `ureq`/rustls, `keyring-core` y el resto del árbol compilan con cargo-ndk (NDK
  r30). El selector de documentos (SAF) importa un archivo por JNI desde `TolochaActivity`; la
  descarga de una lista por HTTP en claro funciona; el teclado del sistema se abre al enfocar un
  campo de texto (formulario de lista y búsqueda), por lo que no hace falta el teclado propio de
  R-03. Sin probar: descarga por HTTPS en Android y almacén de claves del sistema (hoy los secretos
  van a un fichero privado de la aplicación).
- **S-2 (`display-resample`) y S-3 (`hwdec` y memoria en la caja de 2 GB)**: sin hacer. Necesitan una
  pantalla real y la caja Android TV; pasan a la especificación 002.
- **ABIs**: Skia no publica binarios para ARM de 32 bits, así que el APK solo lleva `arm64-v8a` y
  `x86_64`. Por decisión del usuario (2026-12-21) ARM de 32 bits se descarta.

## Decisiones que se apartan de la descripción técnica aportada

1. **Identidad de canal**: la descripción técnica decía "tvg-id o nombre normalizado + grupo". Se
   aplica lo aclarado en la especificación (FR-034): nombre normalizado **sin sufijos de calidad**,
   y el grupo solo como desempate.
2. **`video-sync=display-resample`**: queda pendiente del spike S-2 (el MVP usa `audio`).
3. **Desentrelazado**: `deinterlace=auto` en lugar de `vf=bwdif`. Usa bwdif solo cuando el
   contenido es entrelazado y no entra en conflicto con el filtro manual.
4. **Crate adicional `tolocha-net`**: aísla `ureq` y rustls para que `tolocha-core` y
   `tolocha-store` compilen y se prueben sin TLS.
