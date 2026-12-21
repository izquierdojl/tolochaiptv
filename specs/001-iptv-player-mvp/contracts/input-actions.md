# Contrato: acciones de entrada (`tolocha-ui::input`)

Toda interacción se traduce primero a una **acción semántica** (`Action`) y la lógica de la
interfaz solo maneja acciones (principio V). Un test por vista comprueba que cada acción disponible
tiene al menos una vía en cada una de las tres columnas (SC-008).

| Acción | Ratón / táctil | Teclado | Mando D-pad / Android TV |
|---|---|---|---|
| `MoveFocus(dir)` | (puntero; hover enfoca) | Flechas, Tab / Mayús+Tab | D-pad |
| `Activate` | Clic / toque | Enter, Espacio | OK / Centro |
| `Back` | Botón "Atrás" visible, botón lateral 4 del ratón | Esc, Retroceso | Atrás |
| `ContextMenu` | Clic derecho / pulsación larga | Tecla Menú, Mayús+F10 | Menú, OK mantenido (≥ 600 ms) |
| `OpenSearch` | Botón de búsqueda | `/`, Ctrl+F | Botón de búsqueda en pantalla; tecla Buscar si existe |
| `OpenPlaylistSwitcher` | Selector en la barra superior | `L` | Botón en la barra superior (alcanzable con D-pad) |
| `ToggleFavorite` | Estrella en la fila / menú contextual | `F` | Menú contextual |
| `ChannelPrev` / `ChannelNext` (reproduciendo) | Rueda arriba/abajo, botones en el panel | Flecha arriba/abajo, RePág/AvPág | Arriba/abajo, Canal+/Canal- |
| `DigitInput(d)` | Teclado numérico en pantalla (panel) | 0–9 | Teclas numéricas; teclado en pantalla desde el panel |
| `ShowOverlay` (reproduciendo) | Mover el ratón / toque | `I`, Enter | OK |
| `Retry` / `NextOnError` | Botones del mensaje de error | Enter sobre el botón enfocado | OK sobre el botón enfocado |
| `MoveItem(dir)` (modo "Mover" en Favoritos) | Arrastrar y soltar | Flechas, Enter confirma, Esc cancela | D-pad, OK confirma, Atrás cancela |
| `ToggleFullscreen` (escritorio) | Doble clic sobre el vídeo | `F11` | — (en TV siempre a pantalla completa) |
| `Settings` | Icono de ajustes | `S` | Botón en la barra superior |

En el reproductor, el panel tiene los botones Atrás, canal anterior, favorito, teclado numérico y
canal siguiente; se recorren con ← y → y se pulsan con OK. El teclado en pantalla no confirma por
tiempo: se confirma con su tecla OK.

## Reglas

- **Foco único**: en cada momento hay exactamente un elemento enfocado y visible; al cambiar de
  vista se restaura el último foco de esa vista (FR-018, FR-040).
- **Navegación espacial**: `MoveFocus` elige el elemento enfocable más cercano en la dirección
  pedida; las listas desplazan para mantener visible la fila enfocada.
- **Entrada numérica**: los dígitos se acumulan (máximo 5) y se confirma con `Activate` o tras
  1,5 s sin pulsaciones (historia 2, escenario 4).
- **Repetición**: mantener pulsado arriba/abajo en una lista acelera el desplazamiento sin
  reproducir canales; en reproducción, el zapping se aplica al soltar si hay más de 3 repeticiones
  en 500 ms (evita abrir decenas de streams).
- **Táctil**: las filas miden al menos 48 dp y los gestos se limitan a toque, pulsación larga,
  desplazamiento y arrastre para reordenar.
