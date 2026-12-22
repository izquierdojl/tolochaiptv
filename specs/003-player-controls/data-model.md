# Data Model: Controles de reproducción y lista lateral de canales

Amplía el [modelo de 001](../001-iptv-player-mvp/data-model.md). Lo no citado no cambia.

## Pista (`tolocha-core::tracks::Track`)

| Campo | Tipo | Notas |
|---|---|---|
| `id` | entero | El que usa el motor; válido solo mientras el canal está abierto |
| `kind` | `Audio` \| `Subtitle` | |
| `ordinal` | entero ≥ 1 | Posición entre las de su clase; nombre visible si no hay otro |
| `language`, `title` | texto opcional | |
| `selected` | booleano | Como mucho una por clase |

Las pistas que no se pueden decodificar no llegan a la interfaz (R-34).

## Elección de pistas (`TrackChoice`)

- `audio`: opcional, una `TrackRef`.
- `subtitles`: opcional, `Off` o una `TrackRef`. Sin valor significa «nunca elegido» y equivale a
  desactivados (FR-018).
- `TrackRef`: `language`, `title` y `ordinal`.

**Correspondencia** (FR-029), en este orden:

1. mismo idioma y mismo título;
2. mismo idioma, si solo una pista lo tiene;
3. mismo orden, solo si la elección no tiene ni idioma ni título.

Sin correspondencia se usa la opción por defecto y la elección guardada no se toca.

### Persistencia: migración 0002

Tabla `track_choices`, clave primaria `(playlist_id, key)` y borrado en cascada con la lista (FR-030):

| Columna | Tipo | Notas |
|---|---|---|
| `playlist_id` | INTEGER | Referencia a `playlists` |
| `key` | TEXT | `ChannelKey`, como en `favorites` |
| `audio_lang`, `audio_title`, `audio_ordinal` | opcionales | Los tres nulos: sin elección |
| `sub_mode` | TEXT opcional | `off` o `track`; nulo: sin elección |
| `sub_lang`, `sub_title`, `sub_ordinal` | opcionales | Solo con `sub_mode = 'track'` |

La fila se crea o actualiza al elegir en el menú, nunca al aplicar un valor por defecto.

## Desplazamiento temporal (`tolocha-core::timeshift::Timeshift`)

| Campo | Notas |
|---|---|
| `behind` | Retraso respecto al directo; 0 al abrir un canal |
| `paused_at` | Momento de la pausa, si la hay |
| `window` | Último inicio, posición y final del búfer publicados por el motor |

Constantes: `STEP` = 5 s, `MAX_BEHIND` = 60 s.

- **Retroceder**: `min(STEP, posición − inicio, MAX_BEHIND − behind)`; suma a `behind`.
- **Avanzar**: `min(STEP, behind, final − posición)`; resta de `behind`.
- Un resultado menor de 0,5 s no se envía al motor y muestra el aviso de límite.
- **Reanudar**: suma a `behind` el tiempo en pausa.

```text
Directo ──retroceder / reanudar──► Con retraso ──avanzar hasta 0──► Directo
Directo | Con retraso ──pausa──► En pausa ──Espacio | BufferFull──► Con retraso
Cualquiera ──otro canal | reconexión | cambio de audio──► Directo (búfer vacío)
```

Solo se puede retroceder, avanzar o pausar en `Playing`. En `Opening`, `Reconnecting` y `Failed` no
hace nada.

## Información de reproducción (`PlaybackStats`)

No se guarda. Todos los campos son opcionales salvo los contadores: ancho, alto, fotogramas por segundo,
formato de vídeo, decodificación por hardware, formato de audio, canales de sonido, idioma del audio,
velocidad de recepción, segundos por detrás y por delante, y fotogramas perdidos. **Nunca** incluye la
dirección del canal (FR-021).

## Capas del reproductor (`tolocha-ui::controllers::player`)

| Estado | Valores |
|---|---|
| `layer` | `None`, `Panel { row, column }`, `Keypad`, `SideList`, `TrackMenu { kind, index }` |
| `panel_visible` | El panel puede verse sin foco (al empezar, con el ratón) |
| `info_visible` | Independiente de `layer`; se mantiene al cambiar de canal |
| `muted` | De la sesión de la aplicación |

`layer` es un único valor, así que no puede haber dos elementos con foco (FR-007). Volver pasa a `None`
(en la lista lateral, primero de canales a carpetas) y, desde `None`, sale de la reproducción (FR-006).
El mensaje de error toma el foco solo si `layer` es `None`.
