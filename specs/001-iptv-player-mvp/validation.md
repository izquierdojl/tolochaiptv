# Validación del MVP

## Rendimiento de arranque y memoria (T114, 2026-12-21)

Build release en Linux x86_64 (Debian, Mesa 25.0.7), 50.000 canales, `--bench-startup`.

| Medida | Resultado | Presupuesto |
|---|---|---|
| Arranque hasta la lista visible | 0,37–0,44 s | < 1 s (SC-002): **cumple** |
| Memoria propia en reposo | 136 MB (RSS 267 MB) | < 180 MB (SC-007): **cumple** |
| Memoria propia reproduciendo 1080p H.264 | 238 MB (RSS 389 MB) | < 250 MB (SC-007): **cumple** |
| En reposo sin GPU (`LIBGL_ALWAYS_SOFTWARE=1`) | 169 MB (RSS 311 MB) | |
| 1080p sin GPU | 355 MB (RSS 520 MB) | no es el caso de referencia |

- La memoria propia es `RssAnon`; el presupuesto se redefinió en la enmienda 0002.
- Con un solo canal: 173 MB de RSS y unos 47 MB propios; unos 70 MB son `libLLVM` y `libgallium`.
- El snapshot de 50.000 canales ocupa 24 MB vivos y el índice de búsqueda 6 MB.
- La medida en 1080p es el máximo muestreado durante `--bench-zap` entre dos canales.
- Sin medir en Android (ver más abajo).

El paso de CI falla si el arranque supera 1 s, si la memoria propia en reposo supera 180 MB o si
arranque o memoria empeoran más de un 10 %.

## AppImage (T116, 2026-12-21)

`platform/linux/appimage/build.sh` genera `TolochaIPTV-0.1.0-x86_64.AppImage` (98 MB). Arranca,
añade una lista, reproduce 720p con `vaapi-copy` y hace los 20 cambios de `--bench-zap`. Sin probar
en otra distribución.

## Paquetes (T115–T117, 2026-12-21)

El workflow de release, lanzado a mano sobre `790cbce`, genera los cinco paquetes: AppImage
(96 MB), Flatpak (11 MB), `.deb` (9 MB), `.rpm` (10 MB) y `.msi` (62 MB).

- `.deb`, `.rpm` y `.msi` además se instalan y arrancan (`--help`) en el propio workflow.
- Sin probar: ejecutar el Flatpak (incluidos los códecs H.264/HEVC), reproducir en Windows y en
  Fedora, y el borrador de release, que solo se crea con un tag `v*`.
- T117 sigue abierta: faltan el APK y el AAB de Android.

## APK de depuración (T038, T039, 2026-12-21)

`platform/android/scripts/build-libmpv.sh` compila libmpv y FFmpeg con los buildscripts de
mpv-android (todo fijado) y `build-apk.sh` genera el APK con cargo-ndk y Gradle. Probado en el
emulador `Medium_Phone` (x86_64, Android 37, teclado y táctil) con NDK r30:

- Instala, arranca, muestra la bienvenida, importa una lista por URL (HTTP en claro) y agrupa los
  canales.
- Reproduce una emisión MPEG-TS de 720p con `mediacodec-copy`; primer fotograma a los 1,7 s.
- Un `adb input tap` demasiado breve no activa las filas; una pulsación de 120 ms sí (un dedo
  real pulsa más tiempo).
- Sin probar: arm64-v8a en dispositivo, mando de televisión, decodificación por
  hardware real (el emulador usa software), memoria y rendimiento en una caja Android TV.
- Pendiente: almacén de claves del sistema, correspondencia de
  firmar una versión de lanzamiento (T117 solo adjunta el APK de
  depuración).

### Importar ficheros en Android (T055)

`TolochaActivity.pickPlaylist` abre el selector de documentos del sistema, copia el documento a
`files/imports/<marca de tiempo>.m3u` y la app llama a ese método por JNI desde un hilo de
trabajo. En el emulador: el formulario muestra el nombre del fichero, propone el nombre de la
lista, la copia privada tiene los mismos bytes y la lista carga sus 4 canales.

- El selector del emulador no indexaba un `.m3u` copiado con `adb push` (lo trata como lista de
  audio), así que se probó con la misma lista guardada como `.txt`; la app acepta cualquier tipo.
- Sin probar: cancelar el selector, ficheros grandes (50.000 canales) y la actividad destruida
  mientras el selector está abierto.

### Teclas del mando en Android (T037)

Slint descarta las teclas Canal+/Canal−, Buscar, Info y los botones de menú del mando, y un evento
que deja sin manejar no vuelve al código nativo. `TolochaActivity.dispatchKeyEvent` las captura
y las pasa por JNI a Rust (`platform/android.rs`), que las convierte en eventos de teclado de
Slint con la tabla de `platform/remote_keys.rs` (con tests): Canal+/− y Anterior/Siguiente cambian
de canal, Buscar abre la búsqueda, Info muestra el panel y Menú contextual abre el menú.

- En el emulador, con `adb shell input keyevent`, `CHANNEL_DOWN`, `CHANNEL_UP` y `MEDIA_NEXT`
  cambian de canal durante la reproducción y `SEARCH` abre la búsqueda en la lista.
- Mientras se reproduce, Buscar no hace nada (el reproductor ignora esa acción, como en escritorio).
- Sin probar con un mando real ni con las teclas de color o de guía.

### ABIs del APK

El APK lleva `arm64-v8a` y `x86_64`. **`armeabi-v7a` (ARM de 32 bits) no está**: Skia, el
renderizador de la interfaz en Android, no publica binarios para esa arquitectura y compilarlo
desde las fuentes queda fuera del MVP. Las cajas de televisión con sistema de 32 bits no podrán
instalarlo. Además, los bindings de `libmpv2-sys` están pregenerados para 64 bits y habría que
generarlos (`use-bindgen`) para ARM de 32 bits.

## Pruebas del usuario sobre la pre-release v0.1.0 (2026-12-21)

- **Linux** (AppImage, Flatpak, `.deb`, `.rpm`): probados a mano por el usuario, funcionan
  correctamente.
- **Windows** (`.msi`): solo comprobado en CI que se instala y arranca (`--help`). Sin probar la
  reproducción ni la interfaz.
- **Android** (APK de depuración): aplazado por decisión del usuario.
