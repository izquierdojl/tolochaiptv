# Quickstart: validación de los controles de reproducción

## Preparación

```sh
cargo build --release
scripts/make-battery.sh /ruta/nueva IP_DEL_EQUIPO
```

La batería se amplía en esta especificación con:

- un canal 1080p de unos 8 Mbit/s con audio en español e inglés, en tonos distintos;
- un canal con subtítulos DVB y otro con subtítulos de texto;
- un canal sin audio;
- un emisor local (`scripts/live-server.py`) que envía a velocidad real y sin admitir rangos. Un servidor
  de archivos normal no sirve para probar la pausa ni el búfer, porque envía todo de golpe.

## Pruebas automáticas

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test -p tolocha-player --features mpv
```

Cubren: el desplazamiento temporal, la correspondencia de pistas, la migración 0002, la tabla de teclas por
contexto, la paridad de entrada, los textos en ambos idiomas y el motor real contra una fuente local.

## Validación manual

Con teclado, después solo con ratón y después solo con el mando (en Linux, flechas, Enter y Esc).

| Paso | Acción | Resultado esperado |
|---|---|---|
| 1 | Reproducir y pulsar `F`, `M` y `B` dos veces | Cada segunda pulsación deshace la primera; el silencio se indica |
| 2 | Tras 40 s, `←` seis veces y `→` hasta el final | Retrocede 30 s, vuelve al directo y avisa en los límites, sin cortes |
| 3 | Espacio; reanudar a los 10 s. Repetir y esperar | Sigue donde estaba; la segunda vez se reanuda sola y avisa |
| 4 | `C`, ir a otra carpeta y activar tres canales; Esc dos veces | El vídeo no desaparece y la lista no se cierra hasta el final |
| 5 | `A` y elegir inglés; cerrar la aplicación y volver al canal | Cambia el tono en menos de 1 s y se recuerda |
| 6 | `S` en los canales con y sin subtítulos | Se activan, se desactivan y se recuerdan; o avisa de que no hay |
| 7 | `--mem`, lista de 50.000, canal de 8 Mbit/s, 2 min, `C` abierta | `max_rss_anon_kb` por debajo de 250.000 (R-30) |
| 8 | `I` y comparar con `ffprobe` | Los datos coinciden, se actualizan y no hay direcciones |
| 8b | `I` y comparar pantalla, procesador y memoria con el monitor del sistema | Coinciden aproximadamente; en Android el procesador no está disponible |
| 9 | `--bench-zap` antes y después del cambio | Sin empeorar más de un 10 % y por debajo de 1,5 s |
| 10 | Cortar el emisor en pausa y reanudar | Se ve lo que quedaba y después «Reconectando…» |
| 11 | Salvapantallas a 1 min; ver un canal 5 min y después salir | No se activa al reproducir y sí después (en pausa también) |
| 12 | Dejar el ratón quieto 3 s sobre el vídeo, sobre un botón y sobre la lista lateral | Solo se oculta sobre el vídeo; reaparece al moverlo |

En Android, repetir los pasos 2 a 8 y 11 en el emulador o en la caja; comprobar además las fuentes de los
subtítulos de texto (R-34) y las teclas Información y Reproducción/Pausa.

Los resultados se anotan en `validation.md`. Referencias: [teclas](./contracts/input-actions.md),
[motor](./contracts/player-engine.md) y [modelo de datos](./data-model.md).
