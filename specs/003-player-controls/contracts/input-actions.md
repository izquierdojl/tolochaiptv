# Contrato: acciones de entrada (cambios)

Sustituye lo indicado del [contrato de 001](../../001-iptv-player-mvp/contracts/input-actions.md); lo
demás sigue vigente. `input::map_key` es la única tabla de teclas.

## Acciones

| Acción | Teclado | Ratón / táctil | Mando |
|---|---|---|---|
| `ToggleFullscreen` (escritorio) | `F`, `F11` | Botón, doble clic | — |
| `ToggleFavorite` | `B` | Botón, estrella, menú | Botón, menú contextual |
| `SeekBack` / `SeekForward` | `←` / `→` | Botones | Izquierda / derecha, botones |
| `TogglePause` | Espacio, Pausa | Botón | Tecla de reproducción/pausa, botón |
| `ToggleMute` | `M` | Botón | Botón |
| `ToggleInfo` | `I` | Botón | Información, botón |
| `ToggleSideList` | `C` | Botón, botón de cerrar | Botón |
| `OpenAudioMenu` | `A` | Botón | Botón |
| `OpenSubtitleMenu` | `S` | Botón | Botón |
| `ShowOverlay` | Enter | Mover el ratón, clic, toque | OK |

## Teclas por contexto

| Tecla | Vídeo | Panel enfocado | Lista lateral | Menú de pistas |
|---|---|---|---|---|
| `←` / `→` | Retroceder / avanzar | Botón anterior / siguiente | Carpetas / canales | — |
| `↑` / `↓` | Cambiar de canal | Cambiar de fila | Mover el foco | Mover el foco |
| Enter / OK | Abrir el panel con foco | Pulsar el botón | Activar | Elegir |
| Espacio | Pausa | Pulsar el botón | Activar | Elegir |
| Canal+/−, RePág, AvPág, rueda | Cambiar de canal | Cambiar de canal | Cambiar de canal; la rueda desplaza la lista | Cerrar y cambiar de canal |
| 0–9 | Número de canal | Número de canal | Número de canal | — |
| Esc / Atrás | Salir | Quitar el foco y ocultar el panel | A carpetas; desde ellas, cerrar | Cerrar |
| `B` | Canal en reproducción | Canal en reproducción | Canal enfocado | — |
| `F` `M` `I` `C` `A` `S` | Su acción | Su acción | Su acción | Su acción; la propia lo cierra |

- **Fuera del reproductor**: `F` pantalla completa, `B` favorito, `S` Ajustes. `M`, `I`, `C` y `A` no hacen
  nada.
- **Campo de texto**: las letras y el espacio se escriben. `F11` sigue funcionando.
- **Mensaje de error** sin otra capa: `←`/`→` y Enter actúan sobre sus botones; `C` abre la lista lateral.
- **Repetición**: las letras y Espacio ignoran la repetición; `←`/`→` la aceptan.
- **OK mantenido** (≥ 600 ms) en un canal de la lista lateral abre su menú contextual.

## Panel

| Fila | Botones |
|---|---|
| 1 | Volver, canal anterior, retroceder, **pausa** (foco inicial), avanzar, canal siguiente |
| 2 | Canales, audio, subtítulos, silencio, favorito, 123, información, pantalla completa (escritorio) |

- Al cambiar de fila, el foco va al botón más cercano en horizontal.
- El panel se oculta a los 4 s sin interacción y pierde el foco. En pausa no se oculta solo.
- Si una fila no cabe, se desplaza en horizontal para mantener visible el botón enfocado; con el dedo se
  arrastra.
