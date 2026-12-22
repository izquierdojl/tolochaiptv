# Feature Specification: Controles de reproducción y lista lateral de canales

**Feature Branch**: `003-player-controls` (se integra en `dev`)

**Created**: 2026-12-22

**Status**: Cerrada (2026-12-22), por decisión del usuario; véase `tasks.md` («Cierre»)

**Input**: User description: "Vamos a refinar un poco la UI y la funcionalidad de la visualización con
lo siguiente: una tecla para pantalla completa (en mpv es «f», ahora ocupada por favoritos; para
favoritos, otra tecla); un pequeño búfer que, al pulsar la flecha izquierda o derecha, permita
retroceder o avanzar lo que el búfer permita; «m» para activar o desactivar el silencio; «i» para ver
información en pantalla de la reproducción, como hace mpv; «c» para ver la lista de canales en el
lateral y poder navegar entre canales y carpetas sin dejar de ver el vídeo, también con un botón; «a»
para ver los canales de audio de la transmisión y elegirlos si procede; «s» para los subtítulos: ver
si hay disponibles y seleccionarlos. Cuando demos por buena esta especificación, publicaremos la
primera release."

En este documento, «carpeta» es un grupo de la lista y «canal de audio» es una pista de audio de la
transmisión. «Panel» es el panel inferior superpuesto que ya existe (001, FR-017).

## Clarifications

### Session 2026-12-22

- Q: ¿Debe poder pausarse un canal en directo con la barra espaciadora y un botón, para seguir después
  donde estaba? → A: Sí, limitada al búfer: al llenarse, el vídeo se reanuda solo desde donde estaba.
- Q: ¿Debe recordar la aplicación la pista de audio y los subtítulos elegidos en cada canal para la
  próxima vez? → A: Sí, por canal y también al cerrar la aplicación; si la pista ya no existe, se usa la
  opción por defecto.
- Q: Al abrir la lista lateral de canales, ¿debe el vídeo encogerse para verse entero o debe la lista
  taparlo en parte? → A: La lista se superpone, con fondo semitransparente, sobre un lado del vídeo, que
  mantiene su tamaño.
- Q: ¿Cómo deben organizarse los botones del panel inferior, que pasan de 5 a unos 14 con las acciones
  nuevas? → A: En dos filas: arriba la reproducción y abajo las opciones; con el panel enfocado, arriba y
  abajo cambian de fila.
- Q (ajuste del usuario durante la implementación): evitar el salvapantallas mientras se reproduce y
  ocultar el ratón tras unos segundos sobre el vídeo. → A: FR-033 y FR-034.
- Q (ajuste del usuario tras publicar la 0.3.0): mostrar también la resolución y la frecuencia vertical de la
  pantalla y el uso de procesador y de memoria del sistema. → A: FR-035.

## Teclas durante la reproducción

| Tecla | Antes | Con esta especificación |
|---|---|---|
| `F` | Favorito | Pantalla completa (`F11` y el doble clic siguen funcionando) |
| `B` | — | Favorito |
| `←` / `→` | Recorrer los botones del panel | Retroceder o avanzar en el búfer; con el panel enfocado, recorrer sus botones |
| `↑` / `↓` | Cambiar de canal | Cambiar de canal; con el panel enfocado, cambiar de fila |
| Espacio | — | Pausar o reanudar; con un elemento enfocado, activarlo |
| `M` | — | Silencio |
| `I` | Mostrar el panel | Información de la reproducción |
| `C` | — | Lista lateral de canales |
| `A` | — | Pistas de audio |
| `S` | Ajustes | Subtítulos |

En las pantallas de navegación cambian solo `F` (pantalla completa) y `B` (favorito); `S` sigue
abriendo Ajustes. El resto de teclas conserva su función en todas partes.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Cambiar de canal sin dejar de ver el vídeo (Priority: P1)

Quien está viendo un canal quiere saber qué más hay. Pulsa `C` o un botón y aparece en el lateral la
lista de canales, con el vídeo todavía visible y sonando. Recorre los canales, sale a las carpetas,
entra en otra y elige un canal, que empieza a verse sin que la lista se cierre.

**Why this priority**: es el cambio que más mejora el uso diario; hoy hay que abandonar el vídeo para
mirar la lista.

**Independent Test**: reproducir un canal, abrir la lista lateral, cambiar de carpeta, reproducir tres
canales seguidos y cerrarla, sin que el vídeo desaparezca, con cada forma de entrada.

**Acceptance Scenarios**:

1. **Given** un canal en reproducción, **When** pulso `C` o el botón «Canales» del panel, **Then** se
   abre la lista lateral con los canales de la carpeta actual y el foco en el canal que estoy viendo,
   y el vídeo sigue reproduciéndose y visible.
2. **Given** la lista lateral abierta en los canales, **When** pulso `←`, volver o el botón de
   carpetas, **Then** veo las carpetas con el foco en la actual; con `→` o Enter entro en la enfocada.
3. **Given** la lista lateral abierta, **When** activo un canal, **Then** ese canal se reproduce, la
   lista sigue abierta con el foco en él y su carpeta pasa a ser la del cambio de canal.
4. **Given** la lista lateral abierta, **When** pulso `↑` o `↓`, **Then** se mueve el foco por la
   lista y no cambia el canal en reproducción.
5. **Given** la lista lateral abierta, **When** pulso `C`, el botón de cerrar, o volver estando en las
   carpetas, **Then** se cierra y sigo viendo el canal actual.

---

### User Story 2 - Teclas de pantalla completa y silencio (Priority: P1)

Quien conoce mpv espera que `F` ponga la pantalla completa y `M` quite el sonido. Los favoritos pasan
a `B`.

**Why this priority**: son las acciones más frecuentes y corrigen una tecla que hoy hace algo
inesperado.

**Independent Test**: con un canal en reproducción, pulsar `F`, `M` y `B` dos veces cada una y
comprobar que la segunda pulsación deshace la primera.

**Acceptance Scenarios**:

1. **Given** la aplicación en una ventana de escritorio, **When** pulso `F` en cualquier pantalla sin
   un campo de texto enfocado, **Then** pasa a pantalla completa; al repetir, vuelve a la ventana.
2. **Given** un canal en reproducción, **When** pulso `M` o el botón de silencio, **Then** el sonido
   se corta y lo veo indicado; al repetir, vuelve al volumen anterior.
3. **Given** el silencio activado, **When** cambio de canal, **Then** el nuevo canal también está en
   silencio y se me indica.
4. **Given** un canal en reproducción o enfocado en una lista, **When** pulso `B`, **Then** se marca o
   desmarca como favorito, y `F` ya no lo hace.

---

### User Story 3 - Retroceder y pausar unos segundos (Priority: P2)

Quien se ha perdido una frase o una jugada pulsa `←` y vuelve unos segundos atrás. Con `→` avanza de
nuevo hasta el directo. Si le interrumpen un momento, pausa con Espacio y sigue donde estaba.

**Why this priority**: aporta mucho valor, pero ver canales no depende de ello y lo limita la memoria
disponible.

**Independent Test**: ver un canal durante un minuto, retroceder hasta el límite y avanzar hasta el
directo, comprobando que la imagen y el indicador coinciden; después, pausar, reanudar y dejar una
pausa hasta que se reanude sola.

**Acceptance Scenarios**:

1. **Given** un canal visto durante al menos 30 segundos, **When** pulso `←`, **Then** la imagen
   retrocede 5 segundos y un indicador breve muestra la distancia al directo.
2. **Given** que he retrocedido, **When** pulso `→`, **Then** avanza 5 segundos, o hasta el directo si
   falta menos.
3. **Given** que estoy en el límite del búfer, **When** pulso la flecha en esa dirección, **Then** el
   vídeo continúa sin cortes y el indicador dice que no hay más.
4. **Given** que he retrocedido, **When** cambio de canal, **Then** el nuevo empieza en directo y el
   búfer del anterior se descarta.
5. **Given** el mando a distancia, **When** pulso izquierda o derecha sin el panel enfocado, **Then**
   retrocede o avanza; **When** abro el panel con OK, **Then** izquierda y derecha recorren sus
   botones, entre ellos los de retroceder y avanzar, y arriba y abajo cambian de fila.
6. **Given** un canal en reproducción, **When** pulso Espacio, la tecla de pausa del mando o el botón
   de pausa, **Then** la imagen y el sonido se detienen y se indica la pausa; al repetir, continúa desde
   el mismo punto, con retraso respecto al directo.
7. **Given** un canal en pausa, **When** el búfer se llena, **Then** el vídeo se reanuda solo desde donde
   estaba y un aviso breve lo explica.

---

### User Story 4 - Elegir la pista de audio (Priority: P2)

Quien ve un canal con varios idiomas pulsa `A`, ve las pistas disponibles y elige la que quiere.

**Why this priority**: es imprescindible en canales multilingües, aunque muchos tienen una sola pista.

**Independent Test**: con un canal de prueba de dos pistas, cambiar de una a otra y comprobar el
idioma que se oye.

**Acceptance Scenarios**:

1. **Given** un canal con varias pistas, **When** pulso `A` o el botón de audio, **Then** veo cada una
   con su idioma o nombre, si se conocen, y cuál está activa.
2. **Given** el menú de audio abierto, **When** elijo otra pista, **Then** se oye esa pista sin
   reiniciar el canal.
3. **Given** un canal con una sola pista, **When** abro el menú, **Then** veo esa pista como activa y
   que no hay otras.
4. **Given** un canal sin audio, **When** abro el menú, **Then** se indica «Este canal no tiene audio».
5. **Given** que elegí una pista en un canal, **When** vuelvo a él, aunque haya cerrado la aplicación,
   **Then** se oye esa pista; los demás canales conservan la suya.

---

### User Story 5 - Activar los subtítulos (Priority: P2)

Quien necesita subtítulos pulsa `S`, comprueba si el canal los ofrece y elige una pista o los
desactiva.

**Why this priority**: es una cuestión de accesibilidad y de idioma, equiparable a la del audio.

**Independent Test**: con un canal de prueba con subtítulos, activarlos, cambiar de pista y
desactivarlos; repetir con un canal que no los tenga.

**Acceptance Scenarios**:

1. **Given** un canal con subtítulos, **When** pulso `S` o el botón de subtítulos, **Then** veo
   «Desactivados» y las pistas disponibles, con la opción activa marcada.
2. **Given** el menú de subtítulos, **When** elijo una pista, **Then** los subtítulos aparecen sobre el
   vídeo; **When** elijo «Desactivados», **Then** desaparecen.
3. **Given** un canal sin subtítulos, **When** abro el menú, **Then** se indica «Este canal no tiene
   subtítulos».
4. **Given** que activé unos subtítulos en un canal, **When** vuelvo a él, **Then** aparecen activados;
   si los desactivé, siguen desactivados.

---

### User Story 6 - Ver la información de la reproducción (Priority: P3)

Quien quiere saber por qué un canal se ve mal, o qué calidad tiene, pulsa `I` y ve los datos técnicos
sobre el vídeo.

**Why this priority**: ayuda a diagnosticar, pero no hace falta para ver la televisión.

**Independent Test**: abrir la información en un canal de características conocidas y comparar los
datos.

**Acceptance Scenarios**:

1. **Given** un canal en reproducción, **When** pulso `I`, la tecla Información del mando o el botón
   de información, **Then** aparecen sobre el vídeo los datos de FR-020 y se actualizan solos; al
   repetir, se ocultan.
2. **Given** un dato que la transmisión no proporciona, **When** miro la información, **Then** aparece
   como no disponible y no con un valor inventado.
3. **Given** la información visible, **When** cambio de canal, **Then** sigue visible con los datos del
   nuevo canal.

### Edge Cases

- **Búfer recién empezado**: justo después de cambiar de canal, `←` retrocede solo hasta lo recibido;
  mientras carga, las flechas no hacen nada.
- **Corte de red tras retroceder**: se sigue viendo lo que quede en el búfer; al agotarse actúa la
  reconexión de 001 (FR-020) y el canal continúa en directo.
- **Transmisión que no permite retroceder**: se indica que no está disponible y el vídeo no se corta.
- **Pausa tras haber retrocedido**: queda menos búfer libre, así que la pausa dura menos; lo ya visto se
  descarta antes que lo pendiente de ver.
- **Corte de red durante la pausa**: la pausa se mantiene y, al reanudar, se ve lo que haya en el búfer
  antes de reconectar.
- **Cambio de canal en pausa**: el nuevo canal empieza reproduciéndose.
- **Canal de caudal muy alto** (por ejemplo, 4K): el búfer abarca menos segundos, pero nunca supera el
  límite de memoria.
- **Pistas que aparecen o desaparecen** durante la emisión: el menú abierto se actualiza; si desaparece
  la pista de audio activa, se pasa a otra disponible.
- **La pista recordada ya no existe**: se usa la opción por defecto sin mostrar un error y se conserva la
  elección, por si la pista vuelve.
- **Subtítulos en un formato no admitido**: no se ofrecen como seleccionables.
- **Error de reproducción**: `←` y `→` recorren los botones del mensaje de error, como hasta ahora; la
  lista lateral puede abrirse para elegir otro canal.
- **Error con la lista lateral abierta**: el mensaje no la tapa y el foco sigue en ella.
- **La lista de canales se actualiza** con la lista lateral abierta: se conserva el foco en el mismo
  canal si existe.
- **Ventana estrecha o móvil en vertical**: la lista lateral deja visible una parte del vídeo.
- **Ratón quieto al abrir un canal con un clic**: se oculta igualmente a los 3 segundos.
- **Teclas dentro de un campo de texto**: las letras se escriben; no ejecutan acciones.
- **Teclas repetidas al mantenerlas pulsadas**: `F`, `M`, `I`, `C`, `A`, `S`, `B` y Espacio actúan una sola vez;
  `←` y `→` se repiten.

## Requirements *(mandatory)*

### Functional Requirements

**Teclas y botones**

- **FR-001**: `F` DEBE alternar la pantalla completa en escritorio desde cualquier pantalla, sin perder
  `F11` ni el doble clic. En Android no tiene efecto, porque ya ocupa toda la pantalla.
- **FR-002**: La tecla de favorito DEBE ser `B` en la reproducción y en las listas; `F` deja de serlo.
- **FR-003**: Durante la reproducción, `M`, `I`, `C`, `A` y `S` DEBEN ejecutar las acciones de la tabla
  «Teclas durante la reproducción», sin distinguir mayúsculas.
- **FR-004**: Cada acción nueva DEBE tener además un botón en el panel, utilizable con ratón, toque y
  mando: retroceder, pausar, avanzar, canales, audio, subtítulos, silencio, información y, en escritorio,
  pantalla completa. Todos DEBEN ser alcanzables en las tres disposiciones (001, FR-041).
- **FR-005**: El panel toma el foco cuando el usuario lo abre con Enter u OK; si aparece solo o al mover
  el ratón, NO lo toma y `←`/`→` siguen actuando sobre el búfer.
- **FR-031**: El panel DEBE organizar sus botones en dos filas: arriba, volver, canal anterior, retroceder,
  pausa, avanzar y canal siguiente; abajo, canales, audio, subtítulos, silencio, favorito, 123,
  información y, en escritorio, pantalla completa. Al tomar el foco, empieza en pausa. Si una fila no cabe
  a lo ancho, todos sus botones DEBEN seguir siendo alcanzables.
- **FR-032**: Con el panel enfocado, `↑` y `↓` DEBEN cambiar de fila y no de canal; Canal+, Canal−,
  RePág, AvPág y la rueda siguen cambiando de canal. Sin el panel enfocado, `↑` y `↓` cambian de canal.
- **FR-006**: Volver DEBE cerrar primero el elemento superpuesto más reciente (menú, lista lateral o
  panel enfocado) y solo salir de la reproducción cuando no quede ninguno. La información se cierra con
  su propia tecla o botón y no retiene la acción de volver.
- **FR-007**: Solo PUEDE haber un elemento con foco a la vez: abrir la lista lateral o un menú cierra el
  panel y cualquier otro menú.
- **FR-034**: En escritorio, el puntero del ratón DEBE ocultarse tras 3 segundos sin moverse sobre la
  superficie de reproducción y reaparecer al moverlo o al salir del reproductor. Sobre los botones, la
  lista lateral o un menú NO se oculta. Ocultarlo o mostrarlo no abre ni cierra el panel por sí mismo.
- **FR-008**: La ayuda de uso y la tabla de teclas de la documentación DEBEN recoger los cambios, y las
  notas de la versión DEBEN avisar del cambio de `F` y `S`.

**Pantalla activa**

- **FR-033**: Mientras se abre, reproduce o reconecta un canal, el sistema DEBE evitar que se active el
  salvapantallas o que la pantalla se apague por inactividad, en Linux, Windows y Android. DEBE dejar de
  evitarlo en pausa, con un error de reproducción, al salir del reproductor y al cerrar la aplicación. Si
  el sistema no lo permite, la reproducción sigue sin mostrar un error.

**Búfer**

- **FR-009**: El sistema DEBE conservar hasta 60 segundos del canal actual, entre lo visto y lo pendiente
  de ver, sin superar el límite de memoria en reproducción de la constitución (250 MB de memoria propia).
- **FR-010**: Cada pulsación de `←` o `→` DEBE mover la reproducción 5 segundos, o hasta el límite
  disponible si es menor.
- **FR-011**: Al moverse, el sistema DEBE mostrar un indicador breve con la distancia al directo y
  avisar cuando se alcance un límite.
- **FR-012**: El búfer DEBE estar solo en memoria y descartarse al cambiar de canal o al salir.
- **FR-013**: El búfer NO PUEDE retrasar el inicio de un canal ni el cambio de canal (001, SC-004).
- **FR-027**: Los usuarios DEBEN poder pausar y reanudar el canal con Espacio, con la tecla de
  reproducción/pausa del mando si existe y con un botón. Si hay un elemento enfocado, Espacio lo activa.
- **FR-028**: Durante la pausa, el sistema DEBE seguir recibiendo el canal y mostrar una indicación de
  pausa; al llenarse el búfer, DEBE reanudar la reproducción desde el punto de pausa y avisar.

**Silencio**

- **FR-014**: El silencio DEBE mantenerse al cambiar de canal y hasta que se desactive o se cierre la
  aplicación; al abrirla, el sonido está activado.
- **FR-015**: El sistema DEBE indicar el silencio al activarlo, al cambiar de canal con él activado y
  siempre que el panel esté visible.

**Pistas de audio y subtítulos**

- **FR-016**: El sistema DEBE listar las pistas de audio y de subtítulos de la transmisión con su idioma
  y nombre si se conocen y, si no, con un número de orden, y marcar la activa.
- **FR-017**: Los usuarios DEBEN poder cambiar de pista sin que el canal se reinicie. Al cambiar de audio, la
  reproducción vuelve al directo y el búfer empieza de nuevo; los subtítulos no lo alteran. La elección se
  mantiene en las reconexiones.
- **FR-018**: Los subtítulos DEBEN estar desactivados en los canales sin una elección recordada.
- **FR-029**: El sistema DEBE recordar por canal, entre sesiones, la pista de audio y los subtítulos
  elegidos (incluido «Desactivados») y aplicarlos al volver a él. La pista se reconoce por idioma y nombre
  y, si no los tiene, por su orden; si no se encuentra, se usa la opción por defecto.
- **FR-030**: Las elecciones DEBEN ser propias de cada lista, conservarse al actualizarla con la
  identidad de canal de 001 (FR-034) y borrarse con ella.
- **FR-019**: Si no hay pistas, o no hay más que una de audio, el menú DEBE decirlo con un mensaje claro.

**Información**

- **FR-020**: La información DEBE incluir el nombre del canal, la resolución, los fotogramas por
  segundo, los formatos de vídeo y de audio, los canales de sonido y el idioma del audio, si la
  decodificación es por hardware, el caudal, los segundos disponibles en el búfer y los fotogramas
  perdidos, y actualizarse al menos una vez por segundo.
- **FR-035**: La información DEBE incluir además datos del equipo: la resolución y la frecuencia vertical de
  la pantalla donde está la ventana, el uso de procesador del sistema y la memoria del sistema usada y
  total. No dependen del canal, se leen solo con la información visible y, si el sistema no los da,
  aparecen como no disponibles.
- **FR-021**: La información NO PUEDE mostrar la dirección del canal ni credenciales (001, FR-045).

**Lista lateral**

- **FR-022**: La lista lateral DEBE superponerse a un lado del vídeo, con fondo semitransparente, sin
  detenerlo ni cambiar su tamaño, manteniendo el contraste de texto de 001 (SC-013) y dejando sin tapar
  al menos el 60 % de su anchura en las disposiciones de TV y escritorio, y al menos un tercio de la
  pantalla en la compacta.
- **FR-023**: DEBE ofrecer las mismas carpetas, en el mismo orden, que la pantalla principal, incluidas
  «Favoritos» y «Vistos recientemente», sin los grupos ocultos, y señalar el canal en reproducción.
- **FR-024**: Activar un canal DEBE reproducirlo sin cerrar la lista. La lista no se cierra por tiempo.
- **FR-025**: Con la lista lateral abierta, `B` y el menú contextual DEBEN actuar sobre el canal
  enfocado; las teclas Canal+ y Canal− y los números siguen cambiando de canal.
- **FR-026**: Al volver a la pantalla principal, el foco DEBE quedar en el último canal reproducido,
  dentro de la carpeta desde la que se eligió.

### Key Entities

- **Búfer de reproducción**: los últimos segundos recibidos del canal actual; tiene un inicio, una
  posición, un final (el directo) y puede estar en pausa. No se guarda.
- **Pista**: componente de audio o de subtítulos de la transmisión, con idioma y nombre opcionales y
  estado activo o no.
- **Elección de pistas**: audio y subtítulos elegidos por el usuario en un canal de una lista; se guarda
  en el dispositivo.
- **Información de reproducción**: datos técnicos del canal actual en un instante; no se guardan.
- **Estado de la lista lateral**: abierta o cerrada, nivel (carpetas o canales) y elemento enfocado.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: El 100 % de las acciones de esta especificación se completan con ratón o toque, solo con
  teclado y solo con el mando; la pantalla completa se exceptúa en Android.
- **SC-002**: Con la lista lateral se cambia a un canal de otra carpeta sin que el vídeo deje de verse,
  salvo durante la carga del canal nuevo.
- **SC-003**: Con una lista de 50.000 canales, la lista lateral aparece en menos de 200 ms y se recorre
  a 60 imágenes por segundo en el equipo de referencia.
- **SC-004**: En un canal de hasta 8 Mbit/s visto durante un minuto, se puede retroceder al menos 30
  segundos o mantener una pausa de al menos 30 segundos sin perder contenido, y cada salto muestra la
  nueva imagen en menos de 500 ms.
- **SC-005**: La memoria propia al reproducir 1080p con el búfer lleno y la lista lateral abierta se
  mantiene por debajo de 250 MB, y el cambio de canal por debajo de 1,5 segundos en red estable.
- **SC-006**: El silencio, los menús y la información responden en menos de 100 ms; el cambio de pista
  de audio se oye en menos de 1 segundo.
- **SC-007**: En la batería de canales de prueba, las pistas y los datos mostrados coinciden con los
  reales en el 100 % de los casos.
- **SC-008**: Ninguna prueba muestra direcciones ni credenciales en la información de la reproducción.
- **SC-009**: Con el salvapantallas configurado a 1 minuto, un canal visto durante 5 minutos sin tocar nada
  no lo activa; tras salir del reproductor, vuelve a activarse en su plazo.

## Assumptions

- `B` (de *bookmark*) se elige para favoritos porque está libre y no choca con las teclas pedidas.
- El salto de 5 segundos es el de mpv. Los 60 segundos de búfer son un máximo: manda la memoria.
- «Avanzar» solo recupera lo retrocedido; no es posible adelantarse al directo.
- El panel actual sigue mostrándose con Enter, OK, el ratón o un toque; `I` y la tecla Información del
  mando pasan a mostrar los datos técnicos.
- Durante la reproducción no hay tecla para Ajustes: se accede desde la pantalla principal.
- Esta especificación amplía 001, que dejaba fuera las pistas de audio, los subtítulos y ver la emisión
  en diferido. De esto último solo se añade el búfer corto en memoria.
- Hace falta ampliar la batería de prueba con canales de varias pistas de audio y con subtítulos.
- «Dar por buena la especificación» significa implementada y validada. La versión sería la 0.3.0 y la
  primera publicada como estable, ya que 0.1.0 y 0.2.0 fueron versiones preliminares. Publicarla es un
  paso aparte que decide el usuario.
- **Fuera de alcance**: pausa más larga que el búfer, control del volumen, grabación, búfer en disco,
  catch-up del proveedor, EPG, idioma preferido común a todos los canales, subtítulos externos, ajuste
  de su aspecto, buscar dentro de la lista lateral y teclas configurables.
