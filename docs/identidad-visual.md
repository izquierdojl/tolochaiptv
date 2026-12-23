# Identidad visual de TolochaIPTV

TolochaIPTV forma parte de la familia Tolocha junto con
[TolochaRadio](https://github.com/izquierdojl/tolocharadio). La Tolocha es una sierra del Bajo
Aragón; la interfaz evoca su **pinar**: verdes de pino casi negros como fondo, ocres de tierra y
sol como acento, y musgo como tono de éxito. El objetivo es una interfaz tranquila y sobria en la
que el protagonista es el vídeo, reconocible como hermana de TolochaRadio.

Este documento es la **fuente única** de los tokens de diseño (principio X de la constitución).
El código los traduce a constantes en un único módulo de tema; ningún componente usa colores,
tamaños o tiempos literales fuera de ese módulo.

## Principios de estilo

1. **Pinar de noche**: tema oscuro por defecto y único en el MVP. Es el adecuado para TV y
   reproducción de vídeo; un tema claro, si se añade, reutilizará los tonos claros de
   TolochaRadio.
2. **El ocre señala**: el ocre es el color de la marca y del foco. Se reserva para el elemento con
   foco, la acción principal y el canal en reproducción; nunca se usa como decoración.
3. **Superficies planas**: capas por tono (950 → 900 → 850 → 800) y sombras discretas. Sin
   desenfoques, texturas, transparencias en cascada ni animaciones decorativas que comprometan los
   60 fps del principio I.
4. **Legible a 3 metros**: tipografía del sistema, tamaños generosos y contraste mínimo de 4,5:1
   en todo texto (la paleta actual supera 6:1 salvo donde se indica).

## Paleta (compartida con TolochaRadio)

### Pino (superficies y texto)

| Token | Hex | Uso |
|---|---|---|
| `pine-950` | `#08100b` | Fondo de la aplicación |
| `pine-900` | `#0f1a12` | Paneles, barra lateral de grupos |
| `pine-850` | `#122016` | Filas alternas, campos de texto |
| `pine-800` | `#17291c` | Líneas y separadores |
| `pine-700` | `#203a28` | Relleno del elemento con foco, separador fuerte |
| `pine-600` | `#2c4f38` | Sierra del emblema, monograma base |
| `pine-500` | `#3c6a4d` | Pinos del emblema |
| `pine-400` | `#5f8f73` | Texto terciario |
| `pine-300` | `#8cb29a` | Texto secundario |
| `pine-200` | `#bcd2c4` | Iconos sobre fondo oscuro |
| `pine-100` | `#deeae2` | Texto principal |

### Ocre (marca y foco) y musgo

| Token | Hex | Uso |
|---|---|---|
| `ochre-300` | `#e2c091` | Sol del emblema, indicador "en reproducción" |
| `ochre-400` | `#d3a568` | **Marca**: anillo de foco, botón principal, favorito activo |
| `ochre-600` | `#a67430` | Pulsado/activo del botón principal |
| `moss-400` | `#b4c47e` | Estado "Reproduciendo", mensajes de éxito |

### Tokens semánticos

| Token | Valor | Notas |
|---|---|---|
| `surface` | `pine-950` | |
| `surface-raised` | `pine-900` | |
| `surface-soft` | `pine-850` | |
| `foreground` | `pine-100` | 15,6:1 sobre `surface` |
| `muted` | `#74a288` | 6,2:1 sobre `surface-raised` |
| `line` / `line-strong` | `pine-800` / `pine-700` | |
| `brand` | `ochre-400` | 8,0:1 sobre `surface-raised` |
| `on-brand` | `#21160a` | Texto sobre botón principal: 7,9:1 |
| `focus-ring` | `ochre-400` | 5,5:1 frente a `focus-fill` |
| `focus-fill` | `pine-700` | Texto `foreground` encima: 10,0:1 |
| `success` | `moss-400` | 9,5:1 sobre `surface-raised` |
| `danger-text` | `#fb7185` | 6,6:1 sobre `surface-raised` |
| `overlay` | `pine-950` al 90 % | Panel superpuesto sobre el vídeo |

### Monogramas (canales sin logo)

Cuando un canal no tiene logo o falla, se muestra un monograma con hasta dos iniciales de sus
palabras significativas sobre uno de ocho tonos, elegido de forma determinista a partir del nombre
normalizado (el mismo canal siempre tiene el mismo tono). Mismos tonos y reglas que TolochaRadio:

| Índice | Hex | Tono |
|---|---|---|
| 0 | `#2c4f38` | Pino |
| 1 | `#4a5a2a` | Musgo |
| 2 | `#7a5520` | Ocre |
| 3 | `#7a3e2e` | Arcilla |
| 4 | `#34495e` | Pizarra |
| 5 | `#5a3a5e` | Ciruela |
| 6 | `#22555a` | Verde azulado |
| 7 | `#6b5d45` | Arena |

Texto del monograma: `#f0f5f1` (contraste ≥ 5,8:1 sobre cualquiera de los tonos).

## Tipografía

- Familia: la del sistema (`system-ui` en escritorio, Roboto en Android). Sin fuentes
  incrustadas, para no añadir peso ni tiempo de arranque.
- Escala base, multiplicada por el factor de densidad de la plataforma:

| Rol | Escritorio / móvil | TV (10 pies) |
|---|---|---|
| Título de vista | 22 px | 40 px |
| Nombre de canal | 15 px | 28 px |
| Texto secundario | 13 px | 22 px |
| Panel superpuesto (canal) | 20 px | 36 px |

- Peso 600 para nombres de canal y títulos; 400 para el resto.

## Foco

- El elemento con foco tiene **relleno `focus-fill` y anillo `focus-ring` de 3 px** (4 px en TV)
  con 2 px de separación, y escala 1,04 en TV. El anillo no depende solo del color: el cambio de
  relleno y de escala lo hace inequívoco a distancia.
- Transición de foco: 120 ms; sin animación si el sistema pide reducir movimiento.

## Forma, espaciado y movimiento

| Token | Valor |
|---|---|
| Radio de esquinas | 10 px (controles), 14 px (tarjetas y emblema), 20 px (diálogos) |
| Rejilla de espaciado | múltiplos de 4 px; 8 px en escritorio, 16 px en TV entre filas |
| Altura de fila de canal | 48 px escritorio, 56 px móvil táctil, 72 px TV |
| Margen seguro de TV | 5 % en cada borde (overscan) |
| Panel superpuesto | aparece en 150 ms, se oculta tras 4 s sin interacción |

## Disposiciones

La interfaz elige una de tres disposiciones y la recalcula al cambiar el tamaño de la ventana o
girar el dispositivo:

| Disposición | Cuándo | Estructura |
|---|---|---|
| **TV** | Android en modo televisión (tipo de interfaz del sistema `TELEVISION`) | Columna de grupos y columna de canales a la vez; escala TV; margen seguro del 5 %; sin gestos |
| **Escritorio** | Resto de casos con anchura ≥ 840 px lógicos | Columna de grupos y columna de canales a la vez; escala escritorio |
| **Compacta** | Anchura < 840 px lógicos (ventana estrecha, tableta en vertical, móvil pequeño) | Una sola columna: pantalla de grupos → pantalla de canales (Atrás vuelve); barra superior con búsqueda y selector de listas; filas de 56 px; escala escritorio |

En Android la aplicación se muestra solo en horizontal. Las tabletas con Android 16 o posterior
ignoran esta restricción y pueden girar a vertical.

El reproductor ocupa siempre toda la pantalla; solo cambia el tamaño del panel superpuesto.

## Sobre el vídeo

Todo lo que se superpone usa el fondo `overlay` y deja ver la imagen.

| Elemento | Forma |
|---|---|
| Panel | Dos filas centradas; si no caben, cada una se desplaza para mantener visible el botón con foco |
| Lista lateral | A la izquierda, a toda altura: 38 % del ancho (máximo 420 px, 720 px en TV) y 66 % en compacta; el canal en pantalla lleva «▶» y el color `playing` |
| Menú de audio o subtítulos | Tarjeta centrada; «●» marca la pista activa |
| Información | Tarjeta arriba a la izquierda (a la derecha con la lista abierta), sin nada enfocable |
| Avisos | Píldora centrada arriba durante 2 s (distancia al directo, límite, reanudación) |
| Pausa y silencio | «⏸ En pausa» sobre el vídeo; «🔇 Silencio» arriba a la derecha |
| Barra de un vídeo | Encima de las filas del panel: transcurrido, trazo `line-strong` con lo cargado en `pine-400` y lo visto y el mando en `brand`, y duración. La zona táctil mide al menos `touch-min`; al apuntar se muestra el tiempo de destino |
| Pantalla final | Tarjeta centrada: siguiente entrada, cuenta atrás y botones en una fila; el foco empieza en «Siguiente» o, si no la hay, en «Ver de nuevo» |

## Progreso en las filas

A la derecha de la fila, antes de la estrella: en un vídeo a medias, el porcentaje sobre una barra fina
(`line-strong` de fondo, `brand` lo visto); en uno terminado, «✓ Visto» en `muted`. Siempre hay texto:
el estado no depende solo del color. Los canales en directo no muestran nada.

## Emblema

`assets/branding/emblem.svg`: la insignia redondeada con degradado de pino, el sol ocre y la
sierra de TolochaRadio, con un **pinar** en primer término y una **parabólica** en la cumbre que emite
**ondas** ocres: televisión, no solo reproducción. El sol es a la vez un **globo** con meridianos, que
evoca internet. `assets/branding/generate.sh` crea los iconos de Android, Windows y el banner. Se usa como icono de la aplicación (incluido el banner de Android TV),
en la pantalla de bienvenida y como marcador del vacío. El nombre se escribe
**Tolocha**<span style="color:#d3a568">**IPTV**</span>: "Tolocha" en `foreground` e "IPTV" en
`brand`, igual que en TolochaRadio.

## Ilustración de estados vacíos

La pantalla de bienvenida y los estados vacíos (lista sin canales, búsqueda sin resultados)
muestran una silueta de sierra y pinar, plana y en tonos `pine-800`/`pine-700`, con el sol en
`ochre-300`. Es un único gráfico vectorial estático: no se anima ni se carga en las vistas de
lista.
