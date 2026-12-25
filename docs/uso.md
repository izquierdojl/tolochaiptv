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
| `I`, tecla Información del mando | Información del programa, o de la señal si no hay guía |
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
volver a abrirlo continúa en ese punto y lo dice durante unos segundos, con el botón **Desde el
principio** (con el mando, OK dos veces). También sirven `Inicio`, el mismo botón del panel o, en el menú
de la entrada, **Ver desde el principio**.

Algunos servidores tardan en llegar a un punto avanzado, sobre todo con archivos MP4 y AVI, porque hay que
descargar antes su índice. La aplicación espera hasta un minuto; a los 5 segundos lo indica y ofrece
**Desde el principio** y **Volver**. En un salto largo, la reproducción sigue en el fotograma clave más
cercano, que puede estar unos segundos antes del punto elegido.

En las listas, la búsqueda, los favoritos, los recientes y la lista sobre el vídeo, cada vídeo a medias
muestra el porcentaje visto y una barra, y cada uno terminado (a partir del 95 %), **✓ Visto**. Desde el
menú de la entrada (botón **⋮**, clic derecho, tecla Menú, pulsación larga u OK mantenido) puedes
**Marcar como visto** o **Marcar como no visto**, que la deja como si no la hubieras abierto. **Borrar historial** también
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

En un canal con guía, `I` o el botón **Información** muestra el programa en emisión, con su descripción, y el
botón **Inf. técnica**. En los demás canales y en los vídeos se pasa directamente a la información técnica.
Para ocultarla, pulsa `I` otra vez.

La información técnica muestra resolución, fotogramas por segundo, formatos, sonido, velocidad de recepción, búfer y
fotogramas perdidos. También la resolución y la frecuencia de la pantalla, y el uso de procesador y de
memoria del equipo (el procesador, no en Android). Lo que la transmisión o el sistema no indican aparece como «No disponible».

## Guía de programación

La guía es la de tu lista (XMLTV) u otra dirección que indiques; la aplicación no trae ninguna.

- **Activarla**: al añadir una lista que declara guía, deja marcada «Guía». En las listas que ya
  tenías, la aplicación lo pregunta una sola vez al actualizarlas. Si una lista no se actualiza nunca
  (por ejemplo, un archivo local), edítala en «Listas» y elige la guía allí, o usa «Ajustes» →
  «Guía de la lista».
- **Actualización**: se renueva sola una vez al día y con «Actualizar ahora».
- **En la lista y en la información**: cada canal con guía muestra el programa en emisión y su avance;
  la información añade el siguiente.
- **Programación de un canal**: menú contextual → «Programación», o el botón «Programación» de la
  información.
- **Parrilla de la carpeta**: `G`, la tecla Guía del mando o el botón «Guía».

| Tecla | Parrilla | Programación de un canal |
|---|---|---|
| `←` `→` | Programa anterior o siguiente | Día anterior o siguiente |
| `↑` `↓` | Canal de arriba o de abajo, a la misma hora | Programa anterior o siguiente |
| RePág, AvPág, CH+, CH− | Página de canales | Página de programas |
| Inicio | Ahora | Ahora |
| Intro, OK, clic o toque | Información del programa | Información del programa |
| `I`, Menú, clic derecho, pulsación larga | Información del programa | Información del programa |
| Esc, Atrás, `G` | Cerrar | Cerrar |

La información de un programa incluye horario, duración, categoría y descripción, según lo que traiga la
guía; `↑` y `↓` desplazan los textos largos. En la parrilla, si está en emisión, ofrece **Ver canal** ya
enfocado: con OK dos veces se empieza a ver.

En la parrilla, para cambiar de carpeta sube desde el primer canal y usa `←` y `→`. Las horas se
muestran en la zona horaria del dispositivo.

## Ajustes

- **Idioma**.
- **Canal al arrancar**: ninguno o el último visto.
- **Avisar de versiones nuevas**: desactivado de entrada. Activado, la aplicación lo comprueba al
  arrancar, como mucho una vez al día, y avisa una sola vez de cada versión.
- **Acerca de TolochaIPTV**: versión, licencia y actualizaciones.
- **Guía de la lista**: activa o desactiva la guía de la lista en uso.
- **Compartir**: tus dispositivos (véase más abajo).
- **Copia de seguridad**: exportar e importar la configuración.
- **Grupos**: oculta los que no quieras ver.

## Compartir entre dispositivos

Los dispositivos de un grupo tienen las mismas listas, favoritos, grupos ocultos, historial,
posiciones de los vídeos y pistas elegidas. No se comparten el idioma, el canal al arrancar ni la
lista en uso. Todo va por tu red local, cifrado; cada dispositivo guarda su copia completa y funciona
aunque los demás estén apagados.

**Unir dos dispositivos** (los dos en la misma red y con la aplicación abierta):

1. En el que ya está configurado, **Ajustes → Compartir → Mostrar código**.
2. En el otro, **Ajustes → Compartir → Escribir código**, elige el primero en la lista y teclea los
   8 dígitos (con el teclado o con las teclas que aparecen en pantalla). Si está recién instalado, usa
   **Unir a mis equipos** en la pantalla de bienvenida.

El código sirve una vez, durante 10 minutos, y se anula a los 5 intentos. Al unirse no se pierde
nada: lo que tuviera cada uno queda en los dos.

En la pantalla del grupo se ven los demás dispositivos y su último contacto, y se puede **Añadir un
dispositivo**, **Sincronizar ahora**, **Cambiar nombre**, **Retirar** uno o **Dejar de compartir**.
Quien sale o es retirado conserva sus datos. Un dispositivo retirado podría seguir hablando con otro
que todavía no se haya enterado, así que abre los demás después de retirarlo.

Con un grupo, borrar una lista o el historial afecta a todos, y se avisa al hacerlo.

**Listas de archivo**: los demás reciben una copia del archivo («Copia de …» en la pantalla de
listas), que se renueva cuando se actualiza en el dispositivo de origen. Si en otro editas la lista y
eliges otro archivo, ese pasa a ser el de origen. Las de más de 64 MB no se envían.

**Si no se encuentran**: comprueba que están en la misma red (no en una red de invitados), que el
cortafuegos permite el puerto 47853, UDP y TCP, **en los dos** y que el router deja pasar el tráfico
entre cable y wifi. En Debian o Ubuntu con `ufw`, en cada equipo:

```sh
sudo ufw allow 47853/udp
sudo ufw allow 47853/tcp
```

**Al abrir y al cerrar**: al cerrar, la aplicación espera a que los demás confirmen el último cambio, y
al abrirla, un vídeo espera a conocer su posición más reciente; en ambos casos, 2 segundos como mucho.

## Copia de seguridad

**Ajustes → Copia de seguridad**, o **Importar una copia** en la pantalla de bienvenida.

- **Exportar**: elige una contraseña de al menos 8 caracteres, escríbela dos veces y elige dónde
  guardar el archivo `TolochaIPTV-AAAA-MM-DD.tolocha`. Incluye las listas con sus direcciones,
  favoritos, historial, posiciones, ajustes y el contenido de las listas de archivo (hasta 64 MB cada
  una). **Sin la contraseña no se puede recuperar.**
- **Importar**: elige el archivo y escribe la contraseña. Antes de cambiar nada se ve qué contiene.
  **Combinar** conserva lo que tienes y añade lo de la copia; **Sustituir** lo reemplaza (no está
  disponible mientras compartes).

Una importación se completa entera o no cambia nada. En un televisor sin selector de archivos,
usa **Compartir**.

## Acerca de y versiones nuevas

La página muestra la versión instalada, el sistema, la licencia, la dirección del proyecto y los
componentes de terceros (**Licencias**). Abrirla no conecta a ningún sitio: la comprobación se hace al
pulsar **Buscar actualizaciones**, y pregunta a GitHub por la última versión publicada.

Si hay una nueva, se ven su número, fecha y novedades (con `↑` y `↓` se desplazan). En Linux y
Windows, **Ver la versión** abre su página en el navegador; si no se puede abrir, se muestra la
dirección. En Android, **Actualizar** la descarga y la instala (véase [android.md](./android.md)).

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
