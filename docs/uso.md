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

Márcalos con la estrella, con la tecla B o desde el menú del canal. Para ordenarlos, elige **Mover**
en el menú, desplaza el canal con las flechas o arrastrándolo y confirma con **Hecho**.

## Ver un canal

Al mover el ratón, tocar la pantalla o pulsar OK aparece el panel con el canal, el grupo, el estado y
dos filas de botones:

- Arriba: **Volver**, **Canal anterior**, retroceder, **Pausa**, avanzar y **Siguiente canal**.
- Abajo: **Canales**, **Audio**, **Subtítulos**, **Silenciar**, favorito, **123**, **Información** y, en
  escritorio, **Pantalla completa**.

Al abrirlo con Enter u OK el foco empieza en **Pausa**: recorre cada fila con izquierda y derecha,
cambia de fila con arriba y abajo y pulsa con Enter u OK. Sin el panel enfocado, esas flechas
retroceden, avanzan y cambian de canal. El panel se oculta solo, salvo en pausa.

| Tecla | Durante la reproducción |
|---|---|
| `←` `→` | Retroceder o avanzar 5 segundos (10 en películas y series) |
| Espacio, tecla de pausa del mando | Pausar y reanudar |
| `↑` `↓`, rueda | Cambiar de canal (en un vídeo, `↑` `↓` abren la barra y la rueda no hace nada) |
| RePág, AvPág, CH+ y CH− | Cambiar de canal |
| `Inicio` | En un vídeo, volver al principio |
| `F` (también F11 y doble clic) | Pantalla completa |
| `M` | Silenciar |
| `C` | Lista de canales sobre el vídeo |
| `A` / `S` | Pistas de audio / subtítulos |
| `I`, tecla Información del mando | Información de la transmisión |
| `B` | Marcar o quitar el canal como favorito |
| Esc, Atrás | Cerrar lo que esté abierto; si no hay nada, salir |


- El cambio de canal se hace dentro del grupo actual.
- Para saltar a un número, tecléalo; el salto se hace tras una pausa. Con el teclado en pantalla,
  confirma con **OK**.
- Si un canal se corta, se reintenta tres veces. Si no arranca, puedes **Reintentar** o pasar al
  siguiente.
- Se reproducen direcciones HTTP, HLS y MPEG-TS; RTMP y UDP todavía no.

Mientras se reproduce un canal no se activa el salvapantallas ni se apaga la pantalla; en pausa y al salir,
sí. El ratón se oculta tras 3 segundos quieto sobre el vídeo y vuelve al moverlo.

## Retroceder y pausar

La aplicación guarda en memoria hasta 60 segundos del canal, entre lo visto y lo pendiente de ver (en
canales de mucho caudal, algo menos). Cada salto son 5 segundos y un aviso indica a qué distancia
estás del directo. En pausa se sigue recibiendo el canal; cuando no cabe más, se reanuda solo. Al
cambiar de canal o de pista de audio se vuelve al directo y el búfer empieza de nuevo.

## Películas y series

Algunas listas incluyen archivos (mkv, mp4, avi…) en lugar de canales en directo. La aplicación los
reconoce al abrirlos, porque tienen duración, y se manejan así:

- **Barra de desplazamiento**, en el panel, con el tiempo transcurrido, lo cargado y la duración. Con el
  ratón o el dedo, pulsa en el punto al que quieras ir o arrastra. Con teclado o mando, `↑` o `↓` la
  enfocan: izquierda y derecha mueven la marca y Enter u OK saltan.
- **Saltos de 10 segundos** con izquierda y derecha; si mantienes la flecha, avanza cada vez más deprisa.
- La carga por delante se guarda solo en memoria, nunca en disco.
- Si el servidor no permite saltar, solo se llega a lo ya cargado y la aplicación lo avisa.

## Continuar donde lo dejaste

La aplicación guarda la posición de cada película o episodio después de 30 segundos de reproducción. Al
volver a abrirlo continúa en ese punto y lo dice; para empezar de nuevo, pulsa `Inicio`, el botón
**Desde el principio** o, en el menú de la entrada, **Ver desde el principio**.

En las listas, la búsqueda, los favoritos, los recientes y la lista sobre el vídeo, cada vídeo a medias
muestra el porcentaje visto y una barra, y cada uno terminado (a partir del 95 %), **✓ Visto**. Desde el
menú de la entrada puedes **Marcar como visto** o **Marcar como no visto**. **Borrar historial** también
olvida las posiciones de esa lista.

Los canales en directo no tienen barra ni guardan posición.

## Al terminar un vídeo

Aparecen **Ver de nuevo** y **Volver**. Si la siguiente entrada de la carpeta es otro vídeo, además
**Siguiente** y una cuenta atrás de 10 segundos, con **Cancelar**, tras la que empieza sola. Después de
tres seguidos sin que toques nada, espera a que elijas.

## Lista de canales sin dejar de ver

Con `C` o el botón **Canales** se abre a la izquierda la lista, con las mismas carpetas que la
pantalla principal. Izquierda o Atrás pasan a las carpetas; derecha o Enter, a los canales. Al elegir
un canal la lista sigue abierta. `B`, el clic derecho, la pulsación larga y OK mantenido actúan sobre
el canal enfocado. Se cierra con `C`, **✕** o Atrás.

## Audio y subtítulos

`A` y `S` muestran las pistas que ofrece el canal. Los subtítulos empiezan desactivados. Lo que eliges
se recuerda para ese canal, también después de cerrar la aplicación. El teletexto no está disponible.

## Información

`I` muestra resolución, fotogramas por segundo, formatos, sonido, velocidad de recepción, búfer y
fotogramas perdidos. También la resolución y la frecuencia de la pantalla, y el uso de procesador y de
memoria del equipo (el procesador, no en Android). Lo que la transmisión o el sistema no indican aparece como «No disponible».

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
