# Feature Specification: Películas y series: archivos de vídeo en línea

**Feature Branch**: `004-video-files` (se integra en `dev`)

**Created**: 2026-12-22

**Status**: Draft

**Input**: User description: "En algunas listas, en lugar de un streaming, se incluye un archivo mkv, avi
o similar que contiene series o películas. En estos casos habría que plantear las siguientes
funcionalidades: PELÍCULAS O SERIES, ARCHIVOS EN LÍNEA. (1) Si es vídeo mkv o avi, cargarlo en caché y
poder desplazarse con una barra de desplazamiento. (2) Poder guardar la posición de vídeos reproducidos
cuando se trate de películas o series (que se vea una barra, porcentaje o similar) y que al reanudar la
reproducción lo tome desde allí."

En este documento, «vídeo» es una entrada de la lista que apunta a un archivo con principio y fin (una
película o un episodio) y «canal en directo» es cualquier otra. «Panel» es el panel inferior de 003.

## Clarifications

### Session 2026-12-22

- Q: Al ver una película, ¿dónde debe guardar la aplicación la parte que va cargando por adelantado? → A:
  Solo en memoria, sin escribir en disco ni descargar la película entera.
- Q: Cuando termina un episodio, ¿debe la aplicación reproducir sola el siguiente de la carpeta o esperar? →
  A: Cuenta atrás de 10 segundos con «Cancelar» y después el siguiente vídeo; tras tres seguidos sin que el
  usuario toque nada, espera.
- Q: Mientras se ve una película, ¿qué deben hacer las teclas arriba y abajo? → A: Abrir el panel con el
  foco en la barra, en lugar de cambiar de entrada; la rueda del ratón tampoco cambia de vídeo.

## Teclas durante la reproducción de un vídeo

| Tecla | Canal en directo (003, sin cambios) | Vídeo |
|---|---|---|
| `←` / `→` | 5 segundos, dentro del búfer | 10 segundos, en toda la duración; mantenidas, avanzan cada vez más deprisa |
| `←` / `→` con la barra enfocada | — | Mover la marca de la barra |
| `↑` / `↓` | Cambiar de canal | Abrir el panel con el foco en la barra; con el panel enfocado, cambiar de fila |
| Rueda del ratón | Cambiar de canal | Sin efecto |
| Espacio | Pausa limitada por el búfer | Pausa sin límite |
| `Inicio` | — | Volver al principio |

Las demás teclas de 003 hacen lo mismo en los vídeos: Canal+, Canal−, RePág, AvPág y los números cambian
de entrada.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Desplazarse por una película con una barra (Priority: P1)

Quien ve una película quiere saber por dónde va y saltar a otra parte. Abre el panel y ve una barra con
el tiempo transcurrido y la duración. La arrastra, o la mueve con las flechas del mando, y la película
sigue desde ese punto.

**Why this priority**: sin ella solo es posible ver la película seguida; es la carencia principal y la
base de las demás historias.

**Independent Test**: reproducir un archivo mkv y otro avi de duración conocida, saltar al 50 %, al 90 %
y al 10 % con cada forma de entrada, y comprobar que la imagen corresponde al tiempo indicado.

**Acceptance Scenarios**:

1. **Given** un vídeo en reproducción, **When** abro el panel, **Then** veo una barra con la posición, el
   tiempo transcurrido, la duración total y la parte ya cargada.
2. **Given** el panel visible, **When** pulso en un punto de la barra o arrastro la marca y la suelto,
   **Then** el vídeo continúa desde ese punto; mientras arrastro, veo el tiempo de destino.
3. **Given** solo el teclado o el mando, **When** pulso `↑` o `↓`, **Then** se abre el panel con el foco en
   la barra y sigo en el mismo vídeo; **When** pulso después `←` o `→`, **Then** la marca se mueve y muestra el tiempo de destino; al dejar de pulsar, el vídeo salta a él.
4. **Given** un vídeo sin el panel enfocado, **When** pulso `←` o `→`, **Then** retrocede o avanza 10
   segundos y un indicador breve muestra la nueva posición y la duración.
5. **Given** un salto a una parte aún sin cargar, **When** el vídeo la está cargando, **Then** se indica la
   carga y puedo volver a saltar o salir sin esperar.
6. **Given** un canal en directo, **When** abro el panel, **Then** no aparece la barra y todo funciona como
   en 003.

---

### User Story 2 - Continuar donde lo dejé (Priority: P1)

Quien deja una película a medias la abre otro día y sigue por donde iba, sin buscar el punto.

**Why this priority**: es la otra mitad de lo pedido; una película o un episodio rara vez se ven siempre
de una sola vez.

**Independent Test**: ver un vídeo hasta un punto conocido, cerrar la aplicación, abrirla, reproducirlo
de nuevo y comprobar que continúa ahí; repetir forzando el cierre.

**Acceptance Scenarios**:

1. **Given** una película que dejé en el minuto 42, **When** la reproduzco de nuevo, aunque haya cerrado
   la aplicación, **Then** continúa en ese punto y un aviso breve dice «Continúa en 42:00» y cómo volver
   al principio.
2. **Given** una película que ha continuado donde la dejé, **When** pulso `Inicio` o el botón «Desde el
   principio», **Then** vuelve al comienzo.
3. **Given** una película empezada en una lista de canales, **When** abro su menú contextual, **Then**
   puedo elegir «Ver desde el principio».
4. **Given** una película vista hasta los créditos, **When** la reproduzco de nuevo, **Then** empieza desde
   el principio.
5. **Given** un canal en directo, **When** vuelvo a él, **Then** empieza en directo, como hasta ahora.

---

### User Story 3 - Ver en la lista qué he visto y cuánto (Priority: P2)

Quien sigue una serie mira la carpeta y distingue los episodios vistos, el que tiene a medias y los
pendientes.

**Why this priority**: hace visible lo que guarda la historia 2 y evita abrir episodios para comprobarlo,
pero continuar funciona sin ello.

**Independent Test**: con una carpeta de tres episodios, ver uno entero, otro a medias y ninguno más, y
comprobar lo que muestra cada fila en todas las listas.

**Acceptance Scenarios**:

1. **Given** un vídeo a medias, **When** lo veo en una lista, **Then** su fila muestra una barra de
   progreso y el porcentaje visto.
2. **Given** un vídeo terminado, **When** lo veo en una lista, **Then** su fila lo indica como «Visto».
3. **Given** un vídeo sin empezar o un canal en directo, **When** lo veo en una lista, **Then** su fila no
   cambia.
4. **Given** que salgo de un vídeo a medias, **When** vuelvo a la lista, **Then** su progreso ya está
   actualizado.
5. **Given** un vídeo a medias o visto, **When** elijo «Marcar como no visto» en su menú contextual,
   **Then** desaparece la indicación y la próxima vez empieza desde el principio.
6. **Given** un episodio a medias o sin empezar, **When** elijo «Marcar como visto» en su menú
   contextual, **Then** su fila muestra «Visto» sin tener que reproducirlo, y si lo abro empieza desde el
   principio.

---

### User Story 4 - Llegar al final y pasar al siguiente (Priority: P3)

Cuando termina un episodio, la aplicación lo reconoce como un final y no como un fallo, y pasa al
siguiente tras una cuenta atrás que se puede cancelar.

**Why this priority**: completa la experiencia; mientras tanto se puede volver a la lista a mano. Que el
final no se trate como un corte (FR-018) es, en cambio, imprescindible desde la historia 1.

**Independent Test**: con una carpeta de cinco vídeos cortos, probar cada una de las opciones y, después,
dejar que se encadenen sin tocar nada hasta que se detengan.

**Acceptance Scenarios**:

1. **Given** un vídeo con otro a continuación en la carpeta, **When** termina, **Then** veo el nombre del
   siguiente, una cuenta atrás de 10 segundos y «Siguiente», «Cancelar», «Ver de nuevo» y «Volver», y no
   aparece ningún mensaje de error ni de reconexión.
2. **Given** la cuenta atrás, **When** llega a cero o elijo «Siguiente», **Then** se reproduce el siguiente
   vídeo de la carpeta.
3. **Given** la cuenta atrás, **When** elijo «Cancelar», **Then** se detiene y las demás opciones siguen
   disponibles, sin que se reproduzca nada.
4. **Given** el último vídeo de la carpeta, o uno seguido de un canal en directo, **When** termina,
   **Then** veo «Ver de nuevo» y «Volver», sin cuenta atrás.
5. **Given** tres vídeos iniciados por la cuenta atrás sin que yo toque nada, **When** termina el tercero,
   **Then** no hay cuenta atrás y la aplicación espera a que elija.

### Edge Cases

- **El servidor no permite saltar**: la barra muestra la posición, pero solo se puede ir a lo que esté
  cargado; al intentar ir más allá, se avisa y el vídeo no se corta. Si había una posición guardada, se
  avisa de que no se puede continuar, empieza desde el principio y la posición guardada no se pierde
  hasta superarla.
- **Duración desconocida**: la entrada se trata como un canal en directo (FR-001): sin barra, porcentaje ni
  posición guardada. Ocurre también con un archivo MPEG-TS (`.ts`) en un servidor que no permite saltar.
- **Archivo sin índice o dañado** (frecuente en avi): se salta al punto más cercano posible; si no se
  puede, se trata como un servidor que no permite saltar.
- **Archivo sustituido por otro de distinta duración** con el mismo nombre: la posición guardada se
  descarta y empieza desde el principio.
- **Corte de red**: se sigue viendo lo cargado; al agotarse actúa la reconexión de 001 (FR-020) y continúa
  en el mismo punto, no desde el principio. Si no se recupera, la posición queda guardada y «Reintentar»
  parte de ella.
- **Corte de red en un servidor que no permite saltar**: al agotarse lo cargado se muestra el error, sin volver
  a empezar por sorpresa. La posición queda guardada; «Reintentar» empieza desde el principio y la conserva
  hasta superarla.
- **Archivo incompleto**: si siempre acaba en el mismo punto antes del final, se agotan los reintentos y se
  muestra el error con la posición guardada.
- **Pausa muy larga**: si el servidor cerró la conexión, al reanudar se reconecta en el mismo punto.
- **Cierre forzado o corte de luz**: se pierden como mucho los últimos 10 segundos de progreso.
- **Vista fugaz**: abrir un vídeo unos segundos no crea progreso ni altera el que ya tuviera.
- **Saltar cerca del final**: el vídeo no termina antes de tiempo ni se bloquea; saltar más allá del final
  lleva al final.
- **Entradas con el mismo nombre**: cada una guarda su progreso según la identidad de 001 (FR-034).
- **Vídeo que desaparece de la lista**: su progreso se conserva por si reaparece.
- **Vídeo que en la lista parece un canal**, o al revés: manda lo que se descubre al abrirlo.
- **Marcar como visto el vídeo que se está reproduciendo** (desde la lista lateral): la reproducción sigue y
  la marca se mantiene al salir; no vuelve a quedar a medias en esa reproducción.
- **Marcar como no visto el vídeo que se está reproduciendo, o borrar el historial**: la reproducción sigue y
  su posición no se vuelve a guardar hasta que se reproduzca de nuevo.
- **La aplicación pasa a segundo plano durante la cuenta atrás**: se cancela; al volver, «Siguiente» sigue
  disponible.
- **Marcado como visto sin abrirlo y resulta ser un canal en directo**: al abrirlo se retira la marca.
- **Cambiar de entrada durante un vídeo** (Canal+, RePág, un número): se guarda la posición antes de cambiar.
- **Cambio de pista de audio**: el vídeo sigue en el mismo punto; la vuelta al directo de 003 (FR-017) solo
  afecta a los canales en directo.
- **Vídeo de caudal muy alto** (por ejemplo, 4K): se cargan menos segundos por adelantado, sin superar el
  límite de memoria.
- **Reloj del sistema modificado**: no altera las posiciones guardadas.

## Requirements *(mandatory)*

### Functional Requirements

**Reconocer un vídeo**

- **FR-001**: El sistema DEBE tratar como vídeo toda entrada que, al abrirse, tenga una duración finita y
  conocida, sea cual sea su formato (mkv, avi, mp4 u otros que ya se reproduzcan), y como canal en directo
  el resto. Una duración que crece mientras se recibe no es conocida: es la de un directo.
- **FR-002**: Reconocer un vídeo NO PUEDE provocar conexiones antes de que el usuario lo reproduzca (001,
  FR-044).
- **FR-003**: Los canales en directo DEBEN conservar todo el comportamiento de 003.

**Barra y saltos**

- **FR-004**: Con un vídeo en reproducción, el panel DEBE mostrar una barra con la posición, el tiempo
  transcurrido, la duración y la parte cargada, actualizada al menos una vez por segundo.
- **FR-005**: Los usuarios DEBEN poder saltar a cualquier punto del vídeo, esté o no cargado, siempre que
  el servidor lo permita.
- **FR-006**: La barra DEBE poder usarse con ratón y toque (pulsar y arrastrar), con teclado y con mando.
  Con el panel enfocado es una fila más, por encima de las dos de 003 (FR-031); `↑` y `↓` llegan a ella y
  salen de ella.
- **FR-033**: Con un vídeo en reproducción y sin nada enfocado, `↑` y `↓` DEBEN abrir el panel con el foco
  en la barra y NO PUEDEN cambiar de entrada; la rueda del ratón tampoco. Al abrir el panel con Enter u OK,
  el foco empieza en la pausa, como en 003.
- **FR-007**: Al mover la marca, el sistema DEBE mostrar el tiempo de destino y saltar una sola vez: al
  soltarla, con Enter u OK, o medio segundo después de la última pulsación. Volver, antes del salto, lo
  cancela.
- **FR-008**: Sin el panel enfocado, cada pulsación de `←` o `→`, y siempre los botones de retroceder y
  avanzar, DEBEN mover el vídeo 10 segundos, o hasta el principio o el final si falta menos. Al mantener la
  tecla, el salto DEBE crecer de forma que una película de 2 horas se recorra en menos de 30 segundos.
- **FR-009**: Cada salto DEBE mostrar un indicador breve con la nueva posición y la duración, en lugar de
  la distancia al directo.
- **FR-010**: Un salto DEBE conservar la pausa, el silencio, la pista de audio y los subtítulos.
- **FR-011**: La pausa de un vídeo NO DEBE tener límite de tiempo ni reanudarse sola.

**Carga anticipada**

- **FR-012**: El sistema DEBE cargar por adelantado la parte siguiente del vídeo y conservar una parte de
  lo ya visto, para absorber cortes breves y repetir saltos cortos sin esperar.
- **FR-013**: La carga DEBE estar solo en memoria, dentro del límite de la constitución (250 MB de memoria
  propia en reproducción a 1080p), y descartarse al cambiar de entrada o al salir.
- **FR-014**: La carga NO PUEDE retrasar el comienzo de la reproducción.

**Guardar y continuar**

- **FR-015**: El sistema DEBE guardar la posición de cada vídeo al menos cada 10 segundos de reproducción,
  y también al pausar, saltar, cambiar de entrada, salir, pasar la aplicación a segundo plano y cerrarla.
- **FR-016**: El sistema DEBE guardar la posición solo cuando se hayan reproducido al menos 30 segundos en
  esa sesión, y dar el vídeo por visto cuando la reproducción alcance el 95 % de su duración. Saltar no
  cuenta por sí solo como reproducir.
- **FR-017**: Al reproducir un vídeo a medias, el sistema DEBE continuar en la posición guardada sin
  preguntar, con un aviso breve, y ofrecer volver al principio con una tecla, un botón del panel y el menú
  contextual. Un vídeo visto empieza desde el principio y sigue como visto hasta que se guarde una posición
  nueva. Lo mismo rige para «Continuar» y para el canal de arranque (001, FR-031 y FR-037).
- **FR-018**: El final de un vídeo NO PUEDE tratarse como un corte: no se reintenta ni se muestra un error.
  El sistema DEBE ofrecer «Ver de nuevo» y «Volver» y, si la entrada siguiente de la carpeta es un vídeo
  según FR-030, también «Siguiente».
- **FR-031**: Si hay un vídeo siguiente, el sistema DEBE mostrar su nombre y una cuenta atrás de 10 segundos
  con «Cancelar», y reproducirlo al terminar esta. Volver también la cancela y sale del reproductor. Durante
  la cuenta atrás NO se conecta con el vídeo siguiente.
- **FR-032**: Tras tres vídeos iniciados seguidos por la cuenta atrás sin ninguna acción del usuario, el
  sistema NO DEBE iniciar otra y espera su elección. Cualquier acción pone el contador a cero.
- **FR-019**: Tras una reconexión, un vídeo DEBE continuar en el punto donde se cortó. Las reconexiones que no
  consiguen avanzar más allá de ese punto DEBEN estar limitadas a las tres de 001 (FR-020). Si el servidor no
  permite saltar, NO se reconecta solo: el sistema muestra el error, explica que ese servidor no permite
  continuar y ofrece «Reintentar» desde el principio. Un corte sin recuperar NUNCA marca el vídeo como visto
  por sí mismo ni inicia la cuenta atrás.
- **FR-020**: Al final de un vídeo, el sistema DEBE dejar de evitar el salvapantallas, como en pausa (003,
  FR-033), salvo mientras dure la cuenta atrás.

**Progreso en las listas**

- **FR-021**: La pantalla principal, la búsqueda, los favoritos, los vistos recientemente y la lista
  lateral DEBEN mostrar en cada vídeo a medias una barra y el porcentaje visto, y en cada vídeo terminado,
  la indicación «Visto». El estado NO PUEDE transmitirse solo con el color.
- **FR-022**: Los usuarios DEBEN poder marcar un vídeo como no visto desde su menú contextual, lo que borra
  su progreso.
- **FR-029**: Los usuarios DEBEN poder marcar un vídeo como visto desde su menú contextual, en todas las
  listas de FR-021, esté a medias o sin empezar, con el mismo efecto que haberlo terminado. El menú ofrece
  «Marcar como visto», «Marcar como no visto» o, si está a medias, ambas.
- **FR-030**: Las opciones de FR-029 DEBEN ofrecerse en las entradas con progreso guardado, en las
  reproducidas como vídeo desde que se abrió la aplicación y en las que por su dirección parecen un archivo de
  vídeo, sin conectarse para averiguarlo (FR-002). En los canales en directo no aparecen.

**Datos guardados**

- **FR-023**: El progreso DEBE ser propio de cada lista, usar la identidad de 001 (FR-034), conservarse al
  actualizar la lista y borrarse con ella.
- **FR-024**: El progreso NO DEBE estar limitado por los 50 elementos del historial: el sistema DEBE
  conservar al menos los 2.000 vídeos más recientes de cada lista y descartar primero los más antiguos.
- **FR-025**: «Borrar historial» DEBE borrar también el progreso de los vídeos de esa lista y decirlo en la
  confirmación.
- **FR-026**: El progreso DEBE guardarse solo en el dispositivo y NO PUEDE incluir direcciones ni
  credenciales (001, FR-045).
- **FR-027**: Si la duración del vídeo difiere en más de un 2 % de la guardada, el sistema DEBE descartar
  la posición y empezar desde el principio.

**Documentación**

- **FR-028**: La guía de uso y la tabla de teclas DEBEN recoger la barra, la reanudación, las indicaciones
  de progreso y las diferencias entre vídeos y canales en directo.

### Key Entities

- **Vídeo**: entrada de la lista con duración finita. Comparte identidad, carpeta, favoritos e historial
  con los canales.
- **Progreso de un vídeo**: última posición y duración (desconocidas si se marcó sin abrirlo), estado (a medias o visto) y momento de la última
  reproducción de un vídeo de una lista; se guarda en el dispositivo.
- **Parte cargada**: tramo del vídeo disponible en memoria alrededor de la posición; no se guarda.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: El 100 % de las acciones de esta especificación se completan con ratón o toque, solo con
  teclado y solo con el mando.
- **SC-002**: En red estable y con un vídeo de hasta 8 Mbit/s, un salto dentro de lo cargado muestra la
  nueva imagen en menos de 500 ms, y fuera de lo cargado, en menos de 2 segundos en el 95 % de los casos.
- **SC-003**: Tras un salto o al continuar un vídeo, la imagen está a menos de 5 segundos del punto
  esperado en archivos con índice.
- **SC-004**: En 20 reproducciones de al menos 30 segundos, interrumpidas de distintas formas, incluido el
  cierre forzado, el vídeo continúa siempre a 10 segundos o menos del punto en que se dejó.
- **SC-005**: Con un vídeo de hasta 8 Mbit/s y la carga completa, un corte de red de 10 segundos no detiene
  la imagen.
- **SC-006**: La memoria propia al reproducir un vídeo de 1080p, tras 20 saltos y con la carga completa, se
  mantiene por debajo de 250 MB.
- **SC-007**: Con 50.000 entradas y 2.000 vídeos con progreso, las listas se recorren a 60 imágenes por
  segundo y el arranque se mantiene por debajo de 1 segundo en el equipo de referencia.
- **SC-008**: El cambio de canal en directo no empeora respecto a la versión anterior y se mantiene por
  debajo de 1,5 segundos.
- **SC-009**: En la batería de prueba, el 100 % de los vídeos que terminan llegan a la pantalla final sin
  errores ni reintentos.

## Assumptions

- «Cargarlo en caché» se entiende como cargar por adelantado una parte en memoria, no como descargar el
  archivo completo. Para saltar a cualquier punto basta con pedir al servidor esa parte, y así se evita
  ocupar varios GB y desgastar el almacenamiento de los TV box.
- «mkv, avi o similar» incluye cualquier archivo de vídeo que la aplicación ya pueda reproducir por HTTP o
  HTTPS; no se añaden formatos ni protocolos.
- La mayoría de los servidores permiten empezar por cualquier punto del archivo; con los que no, se aplica
  lo descrito en Edge Cases.
- Continuar es automático porque así se pidió; no se muestra una pregunta previa.
- El salto de 10 segundos es habitual en películas; en directo se mantienen los 5 segundos de 003.
- El umbral del 95 % deja fuera los créditos en la mayoría de películas y episodios.
- El progreso no distingue entre películas y series: cada episodio es una entrada independiente.
- El vídeo siguiente es el que va a continuación en la carpeta, en el orden de la lista. También ocurre con
  películas sueltas, porque la aplicación no las distingue de los episodios.
- Los vídeos vistos antes de esta versión no tienen progreso.
- Hace falta ampliar la batería de prueba con archivos mkv, avi y mp4 cortos generados para ello, uno sin
  índice, y un servidor de prueba que no permita saltar.
- Depende de 001 (identidad, historial y reconexión) y de 003 (panel, teclas e indicadores).
- Se marca de uno en uno; marcar una carpeta entera o todos los episodios anteriores queda fuera.
- **Fuera de alcance**: descargar para ver sin conexión, caché en disco, miniaturas al mover la barra,
  agrupar episodios por serie y temporada, carpeta «Seguir
  viendo», carátulas y sinopsis, capítulos, velocidad de reproducción, subtítulos externos, archivos
  locales, acceso Xtream Codes y sincronización del progreso entre dispositivos.
