# Validación del MVP

## Rendimiento de arranque y memoria (T114, 2026-12-21)

Build release en Linux x86_64 (Debian, Mesa 25.0.7), 50.000 canales, `--bench-startup`.

| Medida | Resultado | Presupuesto |
|---|---|---|
| Arranque hasta la lista visible | 0,37–0,44 s | < 1 s (SC-002): **cumple** |
| Memoria en reposo (RSS) | 267 MB (136 MB propios) | < 120 MB (SC-007): **no cumple** |
| Lo mismo con un solo canal | 173 MB (≈ 47 MB propios) | |
| Lo mismo sin GPU (`LIBGL_ALWAYS_SOFTWARE=1`) | 311 MB (169 MB propios) | |

- Con un canal, unos 70 MB son del driver OpenGL del sistema (`libLLVM`, `libgallium`).
- El snapshot de 50.000 canales ocupa 24 MB vivos y el índice de búsqueda 6 MB.
- Con `MALLOC_ARENA_MAX=2` el RSS baja unos 27 MB.
- Sin medir: memoria reproduciendo 1080p (presupuesto < 250 MB).

El paso de CI falla si el arranque supera 1 s o si arranque o memoria empeoran más de un 10 %;
superar los 120 MB solo genera un aviso mientras no se decida qué hacer. T114 sigue abierta.
