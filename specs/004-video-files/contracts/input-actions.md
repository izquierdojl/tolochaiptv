# Contrato: acciones de entrada (cambios)

Sustituye lo indicado del [contrato de 003](../../003-player-controls/contracts/input-actions.md); lo demás
sigue vigente. `input::map_key` es la única tabla de teclas. Los canales en directo no cambian.

## Contextos nuevos

`Video` (vídeo sin nada enfocado), `Bar` (barra enfocada) y `End` (opciones finales).

| Tecla | `Video` | `Bar` | `End` |
|---|---|---|---|
| `←` / `→` | Saltar 10 s; mantenida, acelera (R-49) | Mover la marca | Opción anterior / siguiente |
| `↑` / `↓` | Abrir el panel con el foco en la barra | `↑` nada; `↓` a la primera fila de botones | — |
| Enter / OK | Abrir el panel con el foco en la pausa | Saltar ya a la marca | Elegir |
| Espacio, Pausa | Pausa | Pausa | Espacio elige; Pausa, nada |
| `Inicio` | Volver al principio | Volver al principio | Ver de nuevo |
| Rueda | Nada | Nada | Nada |
| Canal+/−, RePág, AvPág, números | Cambiar de entrada | Cambiar de entrada | Cambiar de entrada |
| Esc / Atrás | Salir | Cancelar la marca pendiente; sin ella, cerrar el panel | Salir |
| `F` `M` `I` `C` `A` `S` `B` | Su acción | Su acción | `F`, `C` y `B`; el resto, nada |

- Desde la primera fila de botones, `↑` va a la barra.
- Cualquier acción pone a cero el contador de vídeos encadenados. Mover el ratón también.
- En `End`, abrir la lista lateral con `C` o pasar la aplicación a segundo plano cancela la cuenta atrás.
- En `Video`, la primera pulsación de `←` o `→` salta al momento; en `Bar` solo mueve la marca (R-49).

## Ratón y toque

| Zona | Acción |
|---|---|
| Barra, pulsar | Saltar a ese punto |
| Barra, arrastrar | Mover la marca con el tiempo de destino; saltar al soltar |
| Opciones finales | Botones |

La zona táctil de la barra mide al menos `touch-min` de alto, aunque el trazo sea más fino.

## Panel en un vídeo

| Fila | Contenido |
|---|---|
| Barra | Tiempo transcurrido, barra con lo cargado y la marca, duración |
| 1 | La de 003, con los botones de retroceder y avanzar a 10 s y «Desde el principio» tras avanzar |
| 2 | La de 003 |

El panel no se oculta mientras hay una marca pendiente.

## Pantalla final

Opciones, por orden: «Siguiente» y «Cancelar» (con cuenta atrás), «Ver de nuevo» y «Volver». El foco empieza
en «Siguiente» y, si no la hay, en «Ver de nuevo». Tras cancelar o tras tres vídeos encadenados, «Siguiente»
sigue disponible, sin cuenta atrás.

## Menú contextual

| Opción | Aparece si |
|---|---|
| «Ver desde el principio» | El vídeo está a medias |
| «Marcar como visto» | Es vídeo (R-43) y no está visto |
| «Marcar como no visto» | Está a medias o visto |

Van después de las de favoritos. Se ofrecen en todas las listas, incluida la lateral y la búsqueda.
