# Quickstart: validación de la especificación 002

Guía para comprobar de extremo a extremo lo que pide esta especificación. Los resultados se anotan
en `specs/002-android-tv-hardening/validation.md` con el formato del
[informe de validación](./data-model.md#informe-de-validación-documento).

## Requisitos previos

| Qué | Para |
|---|---|
| Caja Android TV de 64 bits (2 GB) con mando y depuración USB o por red activada | historias 1, 5 y 6 |
| Un PC en la misma red con `adb`, Python 3 y FFmpeg | servir la batería y leer logcat |
| Pantalla que admita 50 y 60 Hz | historia 6 |
| Un equipo con Windows 10/11 y una sesión Linux con Wayland (además de X11) | historia 5 |
| Los cuatro secretos de firma en GitHub ([contrato](./contracts/release-signing.md)) | historia 4 |

Comprobar la arquitectura de la caja: `adb shell getprop ro.product.cpu.abilist` debe incluir
`arm64-v8a`.

## 1. Preparar la batería de canales

En el PC, en una carpeta vacía:

```bash
# 60 s de vídeo de prueba por formato (patrón de colores y tono), sin contenido de terceros
ffmpeg -f lavfi -i testsrc2=size=1920x1080:rate=50 -f lavfi -i sine=f=440 -t 60 \
  -c:v libx264 -preset veryfast -c:a aac -f mpegts b01_h264_1080p50.ts
ffmpeg -f lavfi -i testsrc2=size=1920x1080:rate=50 -f lavfi -i sine=f=440 -t 60 \
  -c:v libx265 -preset veryfast -c:a aac -f mpegts b02_hevc_1080p50.ts
ffmpeg -f lavfi -i testsrc2=size=1920x1080:rate=50 -f lavfi -i sine=f=440 -t 60 \
  -c:v libx265 -pix_fmt yuv420p10le -preset veryfast -c:a aac -f mpegts b03_hevc10_1080p50.ts
ffmpeg -f lavfi -i testsrc2=size=1280x720:rate=25 -f lavfi -i sine=f=440 -t 60 \
  -c:v libx264 -preset veryfast -c:a aac -f hls -hls_time 4 -hls_list_size 0 b04_h264_720p25.m3u8
ffmpeg -f lavfi -i testsrc2=size=1920x1080:rate=60 -f lavfi -i sine=f=440 -t 60 \
  -c:v libx264 -preset veryfast -c:a aac -f mpegts b05_h264_1080p60.ts
cargo run -p tolocha-core --example gen_fixture -- 50000 > huge_50k.m3u
python3 -m http.server 8765
```

Crear `bateria.m3u` con una entrada `#EXTINF` por archivo apuntando a `http://<IP del PC>:8765/…`.
Para las pruebas de 30 minutos, reproducir los `.ts` en bucle (`-stream_loop -1` al generar o un
archivo de 30 minutos).

## 2. Historia 1: medidas en la caja

Instalar el APK de la versión a validar y añadir `bateria.m3u` y `huge_50k.m3u`. Lanzar con
diagnósticos ([contrato](./contracts/diagnostics.md)) y leer en otra terminal
`adb logcat -s TolochaIPTV`:

| Paso | Orden | Se anota | Criterio |
|---|---|---|---|
| Arranque | `--es tolocha.args "--bench-startup"` (5 veces, en frío con `-S`) | mediana de `startup_ms` | < 1000 (SC-003, no bloquea) |
| Fluidez | `"--fps"` y recorrer `huge_50k` con la cruceta | `fps ui` mínimo sostenido | 60 (SC-004, no bloquea) |
| Memoria en reposo | `"--mem"`, 2 min en la lista de grupos | `max_rss_anon_kb` | < 180 MB (SC-002, **bloquea**) |
| Memoria a 1080p | `"--mem"`, B01 durante 30 min | `max_rss_anon_kb` y su evolución | < 250 MB y sin crecimiento sostenido (SC-002, **bloquea**) |
| Cambio de canal | `"--bench-zap 20"` sobre la batería | `median_ms`, `p95_ms` | p95 < 1500 (SC-003, no bloquea) |
| Batería | reproducir B01–B05 | decodificación (`adb logcat` de mpv con `--verbose`: `hwdec` usado), imagen sí/no | todos reproducen o muestran mensaje; ninguno cierra la app ni deja negro sin explicación (FR-004) |

Contrastar la memoria con `adb shell dumpsys meminfo io.github.izquierdojl.tolochaiptv` (columna
*Private Dirty*, sin *Graphics* ni *GL/EGL mtrack*).

## 3. Historia 2: credenciales

1. Añadir una lista con usuario y contraseña en la URL (puede ser la batería servida por el PC con
   una ruta tipo `http://usuario:clave@<IP>:8765/bateria.m3u`).
2. Con una construcción de depuración: `adb shell run-as io.github.izquierdojl.tolochaiptv ls -R`
   y `grep -r clave` en sus archivos: no debe aparecer en claro ni existir `secrets.json`.
3. `adb logcat -d | grep -c clave` debe dar 0.
4. Migración: instalar una construcción local de la 0.1.0 firmada con la clave de depuración local,
   añadir la lista con credenciales, actualizar encima con la versión nueva (misma clave) y
   comprobar que la lista se actualiza y que `secrets.json` ha desaparecido (SC-006). En escritorio,
   lo mismo pasando de un perfil con `secrets.json` (llavero bloqueado) a uno con llavero
   disponible.

## 4. Historia 3: HTTPS

| Caso | Origen | Esperado |
|---|---|---|
| Válido | una lista de pruebas del propio repositorio servida desde `raw.githubusercontent.com` | se descarga; tiempo similar al de escritorio (±20 %, SC-007) |
| Redirección | la misma ruta por `http://` en un servidor que redirija a `https://` | se sigue y se descarga |
| Caducado, autofirmado, nombre incorrecto | servidores de prueba públicos de certificados inválidos, o un servidor local con certificado autofirmado | mensaje específico de certificado, distinto de "sin conexión", sin opción de continuar (FR-010) |

## 5. Historia 4: APK firmado

1. Con los secretos configurados, publicar una versión de prueba (etiqueta `v*` en `main` cuando
   toque publicar) o ejecutar localmente `build-apk.sh --release` con las variables exportadas.
2. `apksigner verify --print-certs TolochaIPTV-<versión>.apk`: certificado del proyecto.
3. Instalar en limpio; después instalar encima otra construcción firmada con versión mayor: las
   listas y ajustes se conservan (SC-008).
4. Revisar el registro del job: ninguna línea con contraseñas ni base64 del almacén.
5. Ejecutar el workflow desde un pull request: produce el APK de depuración y termina en verde.

## 6. Historia 5: guía rápida del MVP en las cuatro plataformas

Seguir las secciones 1 a 5 de `specs/001-iptv-player-mvp/quickstart.md` en Linux X11, Linux
Wayland (`echo $XDG_SESSION_TYPE` = `wayland`), Windows (paquete `.msi`: instalar, añadir lista,
reproducir con imagen y sonido) y la caja. Anotar cada escenario y completar la matriz de paridad;
cada fallo es una incidencia.

## 7. Historia 6: sincronización con la pantalla

Para cada pantalla (50 Hz y 60 Hz) y cada emisión (25, 50 y 60 fps), reproducir 30 minutos con
`"--fps --video-sync audio"` y otros 30 con `"--fps --video-sync display-resample"`. Anotar al final
`drops`, `delayed` y `mistimed` de la última línea `sync`. Decidir según R-27 y registrar la
decisión en `research.md`.

## Criterio de cierre

La especificación se cierra cuando hay informe de la caja y de las cuatro plataformas, las
memorias de la caja están por debajo de los límites de la constitución, el APK firmado se ha
publicado y verificado, y las decisiones de R-27 están registradas. Los objetivos que no bloquean y
no se alcancen quedan como incidencias abiertas.
