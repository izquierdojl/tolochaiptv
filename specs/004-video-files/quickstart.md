# Quickstart: validación de películas y series

## Preparación

```sh
cargo build --release
scripts/make-battery.sh /ruta/nueva IP_DEL_EQUIPO
scripts/file-server.py /ruta/nueva/videos --port 8766
```

La batería se amplía con una carpeta `videos` y su grupo en `bateria.m3u`:

- mkv de 10 minutos, 1080p a 8 Mbit/s, con dos pistas de audio y el tiempo impreso en la imagen;
- avi, mp4 y HLS terminado, de 4 minutos;
- mkv y avi sin índice;
- cinco vídeos de 45 segundos, para el progreso y el encadenado.

`scripts/file-server.py` es nuevo. Sirve con rangos en `/range/`, sin ellos en `/norange/` y con un corte de
10 segundos en `/cut/`, y corta siempre a la mitad en `/truncated/` (con `/truncated-norange/` sin rangos). `scripts/live-server.py` sigue haciendo de directo.

## Pruebas automáticas

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test -p tolocha-player --features mpv
```

Cubren: reconocer un vídeo por la dirección y al abrirlo, saltos y pulsación mantenida, reglas del progreso,
final frente a corte, migración 0003, teclas por contexto, paridad de entrada, textos y el motor real contra
un servidor local con y sin rangos.

## Validación manual

Con teclado, después solo con ratón y después solo con el mando (en Linux, flechas, Enter y Esc).

| Paso | Acción | Resultado esperado |
|---|---|---|
| 1 | En el mkv: `↓`, `→` hasta el 50 %, soltar; pulsar al 90 % y al 10 % | La imagen coincide con el tiempo indicado y sigue en el mismo vídeo |
| 2 | Repetir el paso 1 con avi, mp4 y HLS terminado | Igual, en menos de 2 s |
| 3 | `→` suelta tres veces; después, mantenida | Avanza 30 s; mantenida, acelera y salta una sola vez al soltar |
| 4 | Pausar 5 minutos, saltar en pausa y reanudar | No se reanuda sola; sigue en pausa tras el salto |
| 5 | Ver 1 minuto, salir, cerrar la aplicación y volver a abrir el vídeo | Continúa donde estaba y avisa; `Inicio` vuelve al principio |
| 6 | Repetir el paso 5 con `kill -9` durante la reproducción | Continúa a 10 s o menos |
| 7 | Mirar el vídeo en la carpeta, favoritos, recientes, búsqueda y lista lateral | Barra y porcentaje en todas; en un directo, nada |
| 8 | Marcar como visto un episodio sin abrir y desmarcarlo | «Visto» y después nada, sin conexiones en el registro del servidor |
| 9 | Dejar correr los cinco vídeos cortos sin tocar nada | Tres encadenados con cuenta atrás; después espera |
| 10 | Cancelar una cuenta atrás; terminar el último de la carpeta | Se detiene; en el último no hay cuenta atrás |
| 11 | `/norange/`: saltar lejos y reabrir a medias | Avisa, no se corta y conserva la posición guardada |
| 12 | `/cut/`: esperar el corte | No se nota, o continúa en el mismo punto; nunca aparece la pantalla final |
| 12b | `/truncated/` y `/truncated-norange/` | Tres reconexiones y error, o error directo sin rangos; nunca «Visto», cuenta atrás ni vuelta al principio por su cuenta |
| 13 | mkv y avi sin índice: saltar y salir antes de que termine | Indica la carga y sale al momento |
| 14 | Cambiar de audio a mitad del vídeo | Se oye en menos de 1 s y sigue en el mismo punto |
| 15 | `--mem`, lista de 50.000, mkv, 20 saltos y `C` abierta | `max_rss_anon_kb` por debajo de 250.000 |
| 16 | `--bench-startup` con 2.000 progresos y `--bench-zap` en directos y en la carpeta de vídeos, antes y después | Sin empeorar más de un 10 %; menos de 1 s y de 1,5 s (FR-014) |
| 17 | Repetir 1 a 4 y 10 de la guía de 003 con un canal en directo | Sin cambios |
| 18 | Con `--verbose`, 20 saltos dentro de lo cargado y 40 fuera; leer los tiempos en el registro | Todos los primeros < 500 ms; al menos 38 de los otros < 2 s (SC-002) |
| 19 | 20 reproducciones de más de 30 s: 5 con Atrás, 5 cambiando de entrada, 5 cerrando la ventana y 5 con `kill -9` | Las 20 continúan a 10 s o menos (SC-004) |
| 20 | `--fps`, lista de 50.000 con 2.000 progresos sembrados; recorrer una carpeta larga y la lista lateral | 60 imágenes por segundo sostenidas (SC-007) |
| 21 | Marcar como no visto el vídeo que se reproduce, seguir 1 minuto y salir | Queda sin progreso |

En Android, repetir los pasos 1, 3, 5, 9, 14, 15 y 20, y pasar a segundo plano:

- a mitad de un vídeo: al forzar el cierre desde el sistema, continúa donde estaba;
- durante una cuenta atrás: se cancela y no se abre el siguiente.

Los resultados se anotan en `validation.md`. Referencias: [teclas](./contracts/input-actions.md),
[motor](./contracts/player-engine.md) y [modelo de datos](./data-model.md).
