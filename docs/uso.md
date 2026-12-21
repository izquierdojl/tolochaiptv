# Uso de TolochaIPTV

## Añadir una lista

Pulsa **Añadir lista** en la bienvenida o en **Listas**. Elige **Dirección (URL)** o **Archivo**.
El nombre, el `User-Agent` y el `Referer` son opcionales; rellena los dos últimos solo si tu
proveedor los pide.

Las entradas no válidas se ignoran y la aplicación indica cuántas han sido.

## Gestionar las listas

En **Listas** (tecla L) puedes activar otra lista y, en cada una:

- **Editar** sus datos.
- **Actualizar ahora**.
- Elegir cuándo se actualiza: nunca, al arrancar o a diario.
- **Borrar**: elimina también sus favoritos, su historial y la copia guardada. El origen no se toca.

Si una actualización falla, se sigue mostrando la última copia guardada.

## Navegar y buscar

La pantalla principal muestra los grupos a la izquierda y los canales a la derecha; en ventanas
estrechas se ve una columna cada vez. Arriba aparecen **Favoritos** y **Vistos recientemente**, y el
botón **Continuar** para volver al último canal.

La búsqueda (`/`) encuentra canales mientras escribes, sin distinguir acentos y tolerando erratas.
Puedes limitarla al grupo actual.

## Favoritos

Márcalos con la estrella, con la tecla F o desde el menú del canal. Para ordenarlos, elige **Mover**
en el menú, desplaza el canal con las flechas o arrastrándolo y confirma con **Hecho**.

## Ver un canal

Al mover el ratón, tocar la pantalla o pulsar OK aparece el panel con el canal, el grupo, el estado y
los botones **Volver**, **Canal anterior**, favorito, **123** y **Siguiente canal**. Con teclado o
mando, recorre los botones con izquierda y derecha y púlsalos con Enter u OK.

- El cambio de canal se hace dentro del grupo actual.
- Para saltar a un número, tecléalo; el salto se hace tras una pausa. Con el teclado en pantalla,
  confirma con **OK**.
- Si un canal se corta, se reintenta tres veces. Si no arranca, puedes **Reintentar** o pasar al
  siguiente.
- Se reproducen direcciones HTTP, HLS y MPEG-TS; RTMP y UDP todavía no.

## Ajustes

- **Idioma**.
- **Canal al arrancar**: ninguno o el último visto.
- **Grupos**: oculta los que no quieras ver.

## Android y Android TV

Consulta [android.md](./android.md): requisitos (solo 64 bits), instalación, mando a distancia y
credenciales.

## Dónde se guardan los datos

En Linux, en `~/.local/share/tolochaiptv/` (datos) y `~/.cache/tolochaiptv/` (registro), o bajo las rutas de
`XDG_DATA_HOME` y `XDG_CACHE_HOME`. Con `--data-dir DIR` se usa otra carpeta.

## Diagnóstico

| Opción | Efecto |
|---|---|
| `--verbose` | Registro detallado |
| `--fps` | Muestra los fotogramas por segundo |
| `--add URL` | Añade una lista antes de abrir la ventana |
| `--bench-startup` | Mide arranque y memoria, escribe el resultado y sale |
| `--bench-zap [N]` | Mide 20 cambios de canal desde el canal N, escribe el resultado y sale |
| `--mem` | Registra cada 5 s la memoria propia (Linux y Android) |
| `--display-fps HZ` | Tasa de refresco de la pantalla para `display-resample` (en Android se lee sola) |
| `--video-sync audio\|display-resample` | Modo de sincronización del vídeo; con `--fps` registra los contadores de temporización |

En Android, estas opciones se pasan en el extra `tolocha.args` del intent y salen por `logcat`
(véase [android.md](./android.md)). Los nombres de los campos de las líneas de medida son estables
dentro de una versión menor.
