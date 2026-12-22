# Data Model: Películas y series: archivos de vídeo en línea

Amplía los modelos de [001](../001-iptv-player-mvp/data-model.md) y
[003](../003-player-controls/data-model.md). Lo no citado no cambia.

## Clase de contenido (`tolocha-core::video`)

- `Media`: `Live` o `Video { duration_ms, seekable }`. Se conoce al abrir (R-43); hasta entonces no hay valor.
- `looks_like_video(url)`: función pura para el menú contextual y el siguiente vídeo. No guarda ni registra la
  dirección.

## Posición (`tolocha-core::video::Transport`)

Sustituye a `Timeshift` mientras `Media` es `Video`. Es puro y recibe el reloj.

| Campo | Notas |
|---|---|
| `position_ms`, `duration_ms`, `seekable` | Lo último publicado por el motor |
| `loaded` | Tramo cargado alrededor de la posición, para la barra |
| `target_ms` | Destino pendiente de un salto; mientras existe, es la posición que se muestra |
| `gesture` | Inicio y dirección de la pulsación mantenida (R-49) |

Constantes: `STEP` = 10 s, `QUIET` = 500 ms, `END_GUARD` = 1 s, `END_MARGIN` = 5 s.

- **Paso**: parte de `target_ms` si existe, no de la posición publicada, que puede ir retrasada.
- **Primer paso**: fuera de la barra salta al momento; en la barra solo mueve `target_ms` (R-49).
- **Límites**: entre 0 y `duration_ms − END_GUARD`. Sin `seekable`, el motor comprueba lo cargado.
- **Pausa**: sin límite. `BufferFull` no la termina en un vídeo.

## Progreso (`tolocha-core::progress`)

| Campo | Tipo | Notas |
|---|---|---|
| `key` | `ChannelKey` | Identidad de 001 (FR-034) |
| `position_ms` | entero ≥ 0 | 0 si está visto |
| `duration_ms` | entero opcional | Nulo si se marcó sin abrirlo |
| `state` | `Partial` \| `Watched` | |

**Reglas** (`ProgressTracker`, una por reproducción):

1. No se guarda nada hasta sumar 30 s de reproducción real. La pausa, la carga y los saltos no suman.
2. Con `position ≥ 95 %` de la duración **durante la reproducción** → `Watched`. Un salto a esa zona no basta:
   cuenta desde el siguiente segundo reproducido, cumplida la regla 1.
3. Llegar al final (`Ended`, nunca un corte sin recuperar) → `Watched`, aunque no se cumpla la regla 1 si el vídeo dura menos de 30 s.
4. En otro caso, `Partial` con la posición: cada 10 s y al pausar, saltar, cambiar, salir, pasar a segundo
   plano y cerrar.
5. Si durante la reproducción se marca el vídeo como visto o como no visto, o se borra el historial, no se
   guarda nada más en esa reproducción. «Ver de nuevo» o volver a abrirlo empieza otra.
6. Si se empezó desde 0 porque el servidor no permite saltar, no se guarda hasta superar la posición previa.

**Al abrir** (`resume_point`): `Partial` → su posición; `Watched` o sin fila → 0. Si la duración real difiere
más de un 2 % de la guardada → 0 y se borra la fila. Si resulta ser `Live` → se borra la fila.

```text
Sin progreso ──30 s vistos──► A medias ──95 % | final──► Visto
Sin progreso | A medias ──«Marcar como visto»──► Visto
A medias | Visto ──«Marcar como no visto» | Borrar historial──► Sin progreso
Visto ──30 s vistos de nuevo──► A medias
```

**Porcentaje mostrado**: `posición × 100 / duración`, redondeado hacia abajo y entre 1 y 99.

### Persistencia: migración 0003

Tabla `video_progress`, clave primaria `(playlist_id, key)` y borrado en cascada con la lista:

| Columna | Tipo | Notas |
|---|---|---|
| `playlist_id` | INTEGER | Referencia a `playlists` |
| `key` | TEXT | Como en `favorites` |
| `position_ms` | INTEGER | |
| `duration_ms` | INTEGER opcional | |
| `state` | TEXT | `partial` o `watched` |
| `seq` | INTEGER | Contador creciente por lista (R-50); índice `(playlist_id, seq)` |

Se conservan las 2.000 filas de mayor `seq`. «Borrar historial» borra
también las de la lista con `clear_progress` (FR-025).

## Sesión de reproducción

`PlaybackState` añade `Ended { channel }`. `PlayRequest` añade `start_ms` opcional. La sesión añade `cut`,
solo para vídeos (R-46):

| Campo de `Cut` | Notas |
|---|---|
| `position_ms` | La posición más avanzada en la que se ha cortado |
| `attempts` | Reconexiones desde entonces, de 0 a 3. Seguir reproduciendo no lo pone a cero |

`cut` se borra al avanzar `END_MARGIN` más allá de `position_ms`, con un salto del usuario, con «Reintentar» y
al abrir otra entrada.

```text
Opening ──primer fotograma──► Playing
Playing ──fin, faltan ≤ 5 s──► Ended ──Ver de nuevo──► Opening (desde 0)
Playing ──fin, faltan > 5 s, no posicionable──► Failed ──Reintentar──► Opening (desde 0)
Playing ──fin, faltan > 5 s, attempts < 3──► Reconnecting (attempts + 1) ──► Playing en la última posición
Playing | Reconnecting ──attempts = 3, posición ≥ 95 %──► Ended
Playing | Reconnecting ──attempts = 3, posición < 95 %──► Failed ──Reintentar──► Opening (última posición)
```

En `Ended` no hace falta la pantalla encendida, salvo durante la cuenta atrás (FR-020).

## Capas del reproductor (`tolocha-ui::controllers::player::Player`)

| Estado | Cambio |
|---|---|
| `layer` | `Bar`: la barra tiene el foco. `End { index }`: opciones finales |
| `media` | Decide si hay barra y qué hacen `↑`, `↓` y la rueda |
| `countdown` | Segundos restantes, si la hay. Se cancela al pasar a segundo plano |
| `chained` | Vídeos seguidos iniciados por la cuenta atrás; máximo 3 |
