# Validación: películas y series

Guía: [quickstart.md](./quickstart.md). Equipo de desarrollo: Linux (Wayland), mpv 0.40.0, 12 procesadores,
compilación release. Batería de `scripts/make-battery.sh`, con `scripts/live-server.py` (directos) y
`scripts/file-server.py` (vídeos) en el mismo equipo.

## Línea base (T001, 2026-12-22, `dev` en cfb282c, antes del cambio)

| Medida | Resultado |
|---|---|
| `--bench-startup`, lista de 50.008 canales (5 veces) | mediana 450 ms (730 en frío); memoria propia 85 MB |
| `--bench-zap`, 8 directos, 20 cambios | mediana 194 ms, máximo 1109 ms, 0 fallos |
| `--bench-zap`, carpeta de vídeos, 20 cambios | mediana 159 ms, máximo 193 ms, 0 fallos |
| Memoria propia tras 2 min, directo 1080p a 8 Mbit/s con 50.000 canales | 184 MB (`max_rss_anon`) |
| Memoria propia tras 2 min, mkv 1080p a 8 Mbit/s | 144 MB (`max_rss_anon`), tratado aún como directo |

La memoria se midió con una compilación release con `debug-assertions`, necesaria para `--play`, y sin abrir
la lista lateral.

## Después del cambio (2026-12-23, mismo equipo)

| Medida | Resultado |
|---|---|
| `--bench-startup`, 50.008 canales y 2.000 progresos (5 veces) | mediana 460 ms; memoria propia 87 MB |
| `--bench-zap`, 8 directos, 20 cambios | mediana 159 ms, máximo 1144 ms, 0 fallos |
| `--bench-zap`, carpeta de vídeos, 20 cambios | mediana 143 ms, máximo 584 ms, 0 fallos; una de cada seis aperturas ronda los 580 ms |
| Memoria propia, 50.019 entradas y 2.000 progresos, mkv 1080p, 20 saltos y lista lateral abierta (45 s) | 179 MB (`max_rss_anon`) |
| Lo mismo con el avi | 215 MB (`max_rss_anon`) |
| Saltos lejanos con la barra en el mkv, servidor local | de 100 a 751 ms |

| Comprobación automática | Resultado |
|---|---|
| `fmt`, `clippy -D warnings`, `cargo test --workspace` con el motor real | 503 pruebas, 0 fallos |
| Motor con mpv 0.42.0 (libplacebo 7.387.0), 3 veces | 24 pruebas, 0 fallos |
| `cargo deny check` | correcto |
| Cobertura de líneas de núcleo y almacén | 92,41 % |
| `cargo ndk check` arm64 | compila; `compileDebugKotlin`, también |

## Validación manual (quickstart.md)

**Linux: aceptada por el usuario el 2026-12-23**, tras ver en directo las pruebas guiadas. Los pasos con `—` no se
ejecutaron en la aplicación real. 
**Android: sin probar.** El usuario cierra T059 el 2026-12-23 y hará las pruebas en móvil y tableta con la versión
publicada; lo que aparezca se abrirá como error.

`guion` = comprobado con eventos de teclado o ratón inyectados en una copia temporal de la aplicación, no a
mano. `parcial` = comprobado solo en parte: paso 7, carpeta y lista lateral; paso 9, el paso automático del
primer episodio al segundo; paso 18, 10 saltos lejanos.


`—` = sin probar. En Android se repiten los pasos 1, 3, 5, 9, 14, 15 y 20.

| Paso | Qué comprueba | Teclado | Ratón | Mando | Android |
|---|---|---|---|---|---|
| 1 | En el mkv: `↓`, `→` hasta el 50 %, soltar; pulsar al 90 % y al 10 % | guion | guion | — | — |
| 2 | Repetir el paso 1 con avi, mp4 y HLS terminado | — | — | — |  |
| 3 | `→` suelta tres veces; después, mantenida | guion | — | — | — |
| 4 | Pausar 5 minutos, saltar en pausa y reanudar | — | — | — |  |
| 5 | Ver 1 minuto, salir, cerrar la aplicación y volver a abrir el vídeo | guion | — | — | — |
| 6 | Repetir el paso 5 con `kill -9` durante la reproducción | guion | — | — |  |
| 7 | Mirar el vídeo en la carpeta, favoritos, recientes, búsqueda y lista lateral | parcial | — | — |  |
| 8 | Marcar como visto un episodio sin abrir y desmarcarlo | guion | — | — |  |
| 9 | Dejar correr los cinco vídeos cortos sin tocar nada | parcial | — | — | — |
| 10 | Cancelar una cuenta atrás; terminar el último de la carpeta | — | — | — |  |
| 11 | `/norange/`: saltar lejos y reabrir a medias | — | — | — |  |
| 12 | `/cut/`: esperar el corte | — | — | — |  |
| 12b | `/truncated/` y `/truncated-norange/` | — | — | — |  |
| 13 | mkv y avi sin índice: saltar y salir antes de que termine | — | — | — |  |
| 14 | Cambiar de audio a mitad del vídeo | guion | — | — | — |
| 15 | `--mem`, lista de 50.000, mkv, 20 saltos y `C` abierta | guion | — | — | — |
| 16 | `--bench-startup` con 2.000 progresos y `--bench-zap` en directos y en la carpeta de vídeos, antes y después | medido | — | — |  |
| 17 | Repetir 1 a 4 y 10 de la guía de 003 con un canal en directo | — | — | — |  |
| 18 | Con `--verbose`, 20 saltos dentro de lo cargado y 40 fuera; leer los tiempos en el registro | — | parcial | — |  |
| 19 | 20 reproducciones de más de 30 s: 5 con Atrás, 5 cambiando de entrada, 5 cerrando la ventana y 5 con `kill -9` | — | — | — |  |
| 20 | `--fps`, lista de 50.000 con 2.000 progresos sembrados; recorrer una carpeta larga y la lista lateral | — | — | — | — |
| 21 | Marcar como no visto el vídeo que se reproduce, seguir 1 minuto y salir | — | — | — |  |
