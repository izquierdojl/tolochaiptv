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

## Pasos del quickstart

`—` sin hacer. T: teclado; R: solo ratón; M: solo mando (flechas, Enter, Esc en Linux).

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
