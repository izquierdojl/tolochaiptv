# Validación: controles de reproducción y lista lateral

Guía: [quickstart.md](./quickstart.md). Equipo de desarrollo: Linux (Wayland), mpv 0.40.0, compilación
release.

## Línea base (T001, 2026-12-22, `dev` en c1902c6, antes del cambio)

Lista de 50.025 canales; canal 1080p H.264 de 7,8 Mbit/s servido con `scripts/live-server.py`.

| Medida | Resultado |
|---|---|
| Memoria propia (`max_rss_anon`) tras 2 min | **304 MB** (188 MB al empezar), seguía subiendo |
| Cambio de canal (`--bench-zap`, 20 cambios) | mediana 178-188 ms, máximo 222-225 ms |

La versión sin cambios ya incumple el presupuesto de 250 MB (principio I): mpv no tiene límite de búfer
propio (research.md R-30).

## Con el búfer limitado (T005, 2026-12-22)

`demuxer-max-bytes=48MiB`, `demuxer-max-back-bytes=1MiB`, `demuxer-donate-buffer=yes`, `cache-secs=60`.

| Medida | Resultado |
|---|---|
| Memoria propia (`max_rss_anon`) tras 2 min | **237 MB** (188 MB al empezar) |
| Cambio de canal (`--bench-zap`, 20 cambios) | mediana 179 ms, máximo 227 ms |

Por debajo de 250.000 kB: no hace falta bajar a 40 MiB (R-30).

## Con todas las historias (2026-12-22)

| Medida | Resultado |
|---|---|
| Memoria propia (`max_rss_anon`) tras 2 min | **235 MB** (187 MB al empezar), sin la lista lateral abierta |
| Cambio de canal (`--bench-zap`, 20 cambios) | mediana 169 ms, máximo 218 ms |

Medido antes de los últimos cambios (aviso de saltos no hechos, salvapantallas y ratón); falta repetirlo.

## Sesión y motor reales contra la batería (2026-12-22)

Sin interfaz: la sesión del núcleo y mpv 0.40.0, con `scripts/live-server.py`. No sustituye a los pasos
manuales, que comprueban teclas, ratón y pantalla.

| Paso | Resultado |
|---|---|
| 2 | Tras 40 s retrocede 46 s y vuelve de 5 en 5 s; cada salto tarda entre 57 y 305 ms |
| 3 | Reanuda a los 10 s donde estaba; la segunda pausa se reanudó sola a los 39 s (con 10 s ya de retraso) |
| 5 | Cambio de audio en 0,5 s; vuelve al directo y en unos 3 s se puede retroceder otra vez |
| 6 | Subtítulos de texto: se activan y se desactivan. DVB: sin probar, no hay fuente |
| 8 | Resolución, fotogramas, códecs, canales e idioma coinciden con `ffprobe` |
| 10 | Sigue en pausa tras el corte; al reanudar muestra 6 s, reconecta 3 veces y da error de red |
| 11 | En KDE, el bloqueo aparece al reproducir y desaparece al liberarlo y al cerrar; también por el portal |

**Fallo encontrado y corregido**: con el búfer lleno, mpv ignoraba algunos saltos en silencio y el retraso
mostrado no era el real. Ahora el motor lo avisa (`JumpIgnored`), no se cuenta y se indica «No disponible».
Justo entonces, durante 1 o 2 segundos, un salto puede no estar disponible.

## Datos del equipo en la información (FR-035, 2026-12-22)

En Linux coinciden con el sistema: 1920×1080 a 60,02 Hz, memoria 8,2 de 16,1 GB (`free`) y procesador entre
el 7 y el 9 % (`vmstat`: 9 %). Las 14 filas caben en TV, escritorio (hasta 480 px de alto) y compacta.
Pendiente: verlo en Android y en Windows, donde solo se han comprobado los tipos del código.

## Comprobaciones automáticas (T063)

`fmt`, `clippy`, 398 pruebas (incluido el motor real) y `clippy` para Android arm64: correctos. En
la CI de la 0.3.0 pasaron además `cargo deny`, la cobertura, los benchmarks y Windows. Sin probar: mpv 0.42.0.

## Pasos del quickstart

El usuario probó la aplicación el 2026-12-22 y la dio por buena, sin registrar los pasos uno a uno; por eso
la tabla queda sin rellenar (véase «Cierre» en `tasks.md`).

`—` sin registrar. T: teclado; R: solo ratón; M: solo mando (flechas, Enter, Esc en Linux).

| Paso | Linux T | Linux R | Linux M | Android |
|---|---|---|---|---|
| 1. `F`, `M`, `B` dos veces | — | — | — | — |
| 2. Retroceder y avanzar | — | — | — | — |
| 3. Pausa y reanudación automática | — | — | — | — |
| 4. Lista lateral | — | — | — | — |
| 5. Audio recordado | — | — | — | — |
| 6. Subtítulos | — | — | — | — |
| 7. Memoria con búfer y lista lateral | — | | | — |
| 8. Información frente a `ffprobe` | — | | | — |
| 9. Cambio de canal antes y después | — | | | |
| 10. Corte del emisor en pausa | — | | | — |
| 11. Salvapantallas | — | | | — |
| 12. Ratón oculto | | — | | |
