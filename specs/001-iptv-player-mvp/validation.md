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
- Sin medir en Android.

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
