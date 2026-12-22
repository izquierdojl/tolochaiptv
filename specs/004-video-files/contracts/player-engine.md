# Contrato: motor de reproducción (ampliación)

Amplía el [contrato de 003](../../003-player-controls/contracts/player-engine.md). `FakeEngine` implementa
lo mismo y registra cada llamada. Ninguna orden bloquea el hilo de la interfaz.

## Órdenes

| Orden | Comportamiento |
|---|---|
| `play` con `start_ms` | Abre en ese punto. Si no se puede saltar, empieza en 0 sin error. Si el punto está más allá del final, **el motor** reabre desde 0 una sola vez y no emite `Ended` (R-47) |
| `seek_to(milisegundos)` | Salto absoluto y exacto. Quien llama ya lo ha limitado (R-44). Conserva la pausa. Si el archivo no es posicionable y el destino no está cargado, no se mueve y emite `JumpIgnored` |
| `select_audio(id)` | En un vídeo posicionable conserva la posición y no vacía la caché (R-48) |
| `seek_by` | Sin cambios; solo se usa en directo |

## Eventos

| Evento | Cuándo |
|---|---|
| `Media(Live \| Video { duration_ms, seekable })` | **Antes** de `FirstFrame`, una vez por apertura |
| `Buffer { start, position, end }` | Sin cambios; en un vídeo, además, tras cada salto |
| `Ended { position_ms }` | Fin de los datos con la última posición conocida. Sustituye a `StreamLost` en este caso; en directo la sesión lo trata igual que hasta ahora |
| `Buffering` / `Playing` | También durante un salto que tarda más de 500 ms |

## Sesión (`tolocha-core::playback::Session`)

- Con `Video` usa `Transport`; con `Live`, `Timeshift`, sin cambios (FR-003).
- Órdenes para la interfaz: `step(dirección)`, `release()`, `seek_to(ms)` y `restart()`. `tick` ejecuta el
  salto pendiente a los 500 ms y entra en `next_deadline`.
- `Ended` → final, corte o error según R-46. Es la única que lo decide, con un máximo de tres reconexiones sin
  superar el punto del corte. En un vídeo no posicionable no reconecta: `Failed` con el motivo `CannotContinue`,
  para que la interfaz explique que el servidor no permite continuar.
- `stop_tracking()`: deja de guardar el progreso en esta reproducción (marcar a mano o borrar el historial).
- Hechos nuevos: `Resumed { position }`, `CannotResume` y `Finished`.
- `take_progress()`: entrega las actualizaciones de progreso pendientes (guardar o borrar). No son hechos
  porque también salen de `tick`, de las órdenes del usuario y del cierre.
- No escribe en el almacén: la aplicación guarda lo que recibe de `take_progress()`.

## Almacén (`Store`)

Ningún método se espera en el hilo de la interfaz (R-50):

| Método | Hilo que llama | Comportamiento |
|---|---|---|
| `progress(lista)` | Trabajo | Espera y devuelve todas las filas; el resultado llega a la interfaz con un mensaje |
| `save_progress(lista, clave, progreso)` | Interfaz | **No espera.** Usa `synchronous=FULL` y descarta lo que pase de 2.000 |
| `delete_progress(lista, clave)` | Interfaz | **No espera.** «Marcar como no visto» |
| `clear_progress(lista)` | Interfaz | **No espera.** Parte de «Borrar historial» |
| `flush(máximo)` | Principal, terminado el bucle de eventos | Espera a lo ya enviado, como mucho 2 s; devuelve si terminó |

Las operaciones se ejecutan en el orden de envío, así que un borrado no puede adelantar a un guardado previo.

## Opciones de mpv

| Opción | Al abrir y en directo | En un vídeo |
|---|---|---|
| `demuxer-max-bytes` | 48 MiB | 32 MiB |
| `demuxer-max-back-bytes` | 1 MiB, ampliable | 16 MiB, ampliable |
| `start` (por archivo) | sin fijar | La posición guardada |
