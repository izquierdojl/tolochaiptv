# Contrato: motor de reproducción (ampliación)

Amplía el [contrato de 001](../../001-iptv-player-mvp/contracts/player-engine.md). `FakeEngine`
implementa lo mismo y registra cada llamada.

## Órdenes nuevas de `PlayerEngine`

Ninguna bloquea el hilo de la interfaz.

| Orden | Comportamiento |
|---|---|
| `set_paused(bool)` | Detiene o reanuda; la recepción continúa hasta llenar el búfer |
| `seek_by(segundos)` | Salto relativo exacto. Quien llama ya lo ha limitado al búfer (R-29, R-31) |
| `set_muted(bool)` | Persiste entre canales |
| `select_audio(id)` | Cambia de pista y vacía el búfer: vuelve al directo (R-33) |
| `select_subtitles(id opcional)` | Sin valor: desactivados |
| `set_stats(bool)` | Activa o detiene la publicación de `Stats` |

`PlayRequest` añade `tracks: TrackChoice`. `play` siempre empieza sin pausa, sin retraso y con los
subtítulos desactivados hasta conocer las pistas.

## Eventos nuevos de `EngineEvent`

| Evento | Cuándo |
|---|---|
| `Tracks(lista)` | Al conocerse las pistas y cada vez que cambian ellas o la selección |
| `Buffer { start, position, end }` | Cada 500 ms mientras hay un canal abierto |
| `BufferFull` | En pausa, al llenarse el búfer; no si la transmisión se ha cortado (R-32) |
| `JumpIgnored(milisegundos)` | El destino de `seek_by` no estaba en el búfer: no ha habido salto y la sesión lo descuenta |
| `Stats(PlaybackStats)` | Cada 500 ms con `set_stats(true)` |

Los eventos de un canal anterior se descartan por el identificador de entrada, como los actuales.

## Sesión (`tolocha-core::playback::Session`)

- Contiene el `Timeshift` del [modelo de datos](../data-model.md) y es la única que decide saltos y
  pausas. Devuelve `Command`, ampliado con las órdenes de la tabla.
- `BufferFull` en pausa → reanuda y produce el hecho `ResumedByFullBuffer`, para el aviso.
- Una reconexión reutiliza el `PlayRequest` con las pistas vigentes (FR-017).
- La sesión no escribe en el almacén: la aplicación guarda la elección con
  `Store::set_track_choice(lista, clave, elección)` y la lee con `Store::track_choice(lista, clave)`.

## Opciones de mpv que cambian

| Opción | Antes | Ahora |
|---|---|---|
| `cache-secs` | 20 | 60 |
| `demuxer-max-bytes` | sin fijar (150 MiB) | 48 MiB |
| `demuxer-max-back-bytes` | sin fijar (50 MiB) | 1 MiB, ampliable con lo libre (`demuxer-donate-buffer`) |
| `sid` (por canal) | sin fijar | `no` |
