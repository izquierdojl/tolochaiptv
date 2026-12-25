# Feature Specification: Guía de programación, datos compartidos entre dispositivos y página «Acerca de»

**Feature Branch**: `005-epg-sync-about` (se integra en `dev`)

**Created**: 2026-12-23

**Status**: Draft

**Input**: User description: "Vamos a plantear las siguientes mejoras: (1) EPG, programación. (2) Base de
datos o configuración compartida en red para varios dispositivos. (3) Página «Acerca de…» con informe de
nueva versión y opciones de descarga." Ampliación del mismo día: "que la lista o configuración de una
implantación se pueda exportar e importar para backup, transferencia entre equipos, etc."

Son cuatro bloques independientes, que se prueban por separado y se publican juntos en la versión 0.5.0.

| Bloque | Historias | Requisitos |
|---|---|---|
| A. Guía de programación | 1, 2 y 3 | FR-001 a FR-017 |
| B. Datos compartidos | 4 y 5 | FR-018 a FR-033 |
| C. Acerca de y versiones | 6 y 7 | FR-034 a FR-042 |
| D. Copia de seguridad | 8 | FR-044 a FR-051 |
| E. Correcciones tras probar la 0.5.0 | 9 y 10 | FR-052 a FR-064 |

FR-043 (documentación) es común a todos.

En este documento, «guía» es la programación de los canales (EPG), «programa» es cada emisión con hora de
comienzo y de fin, «dispositivo» es una instalación de TolochaIPTV, «grupo de dispositivos» son los que
comparten datos entre sí y «vídeo» es una película o un episodio, como en 004.

## Clarifications

### Session 2026-12-23

- Q: ¿Cómo se comunican los dispositivos que comparten datos? → A: Conexión directa entre ellos en la red
  doméstica, sin carpeta compartida ni servidor.
- Q: ¿Cómo se obtiene la versión nueva? → A: En Android, la aplicación descarga el APK y abre el instalador del
  sistema; interesa sobre todo en el móvil. En PC (Linux y Windows) basta con informar de la versión y
  ofrecer el enlace.
- Q: ¿Deben compartir los dispositivos también lo que se ha visto (vistos recientemente y posición de los
  vídeos)? → A: Sí, se comparte todo siempre, sin opción de excluirlo en un dispositivo.
- Q: ¿Se publica una versión por bloque o una sola con todos? → A: Una sola, la 0.5.0, con los cuatro bloques (el
  usuario revisó así su primera respuesta, que eran tres versiones).
- Q: ¿Debe la aplicación preguntar antes de descargar por primera vez la guía que trae una lista? → A: En las listas
  nuevas, casilla ya marcada en el formulario; en las que ya existían, se pregunta una sola vez.
- Q: ¿Llegan a los demás dispositivos las listas añadidas desde un archivo local? → A: Sí, como una copia que se
  renueva cuando la lista se actualiza en el dispositivo que tiene el archivo.
- Q: ¿Se renueva la guía cada día aunque la lista no se actualice nunca? → A: Sí, con la guía activada, como mucho una
  vez al día y sea cual sea la política de la lista.
- Q (ampliación del usuario): exportar e importar la configuración, para copia de seguridad o transferencia entre
  equipos. → A: Bloque D: historia 8 y FR-044 a FR-051.

### Session 2026-12-24

Resultado de las primeras pruebas del usuario con la 0.5.0 publicada:

- Una película o un episodio a medias no llega a arrancar, porque la espera de 10 segundos la corta; lo mismo al
  empezarla y saltar hacia delante. → Historia 9, FR-052 a FR-055.
- Hace falta una opción para arrancar desde el inicio. → Historia 9, FR-056. Existe en el menú contextual (004, FR-017),
  pero no está a la vista ni aparece cuando el vídeo no se abre.
- Hay que sincronizar al iniciar y al salir para evitar descuadres. → Historia 10, FR-059 a FR-061.
- Hay que poder quitar desde la lista la marca de visto o a medias. → Historia 9, FR-057 y FR-058. Existe en el menú
  contextual (004, FR-022), pero no está a la vista.
- Dos equipos con cortafuegos no se encontraban. → FR-062.
- Q: ¿Se puede reproducir rápido desde el minuto 80, sin cargar lo anterior, como hace Hypnotix? → A: Sí; es lo que
  exige FR-063. Esperar más (FR-052) solo cubre lo que el servidor tarda de verdad.
- Q: ¿Continuar sin preguntar, con el botón unos segundos, o preguntar siempre? → A: Lo primero.
- Q: ¿Marcar o desmarcar una carpeta entera? → A: No hace falta.
- El usuario confirma que las correcciones funcionan y pide ver la información del programa al pulsarlo en la guía y con
  «Información» durante la reproducción, con un botón «Inf. técnica». → FR-015 (antes, pulsar reproducía) y FR-064.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Saber qué echan ahora y después (Priority: P1)

Quien recorre los canales ve, junto a cada nombre, el programa que se emite en ese momento. Al cambiar de
canal, el panel le dice qué está viendo, cuánto queda y qué viene a continuación.

**Why this priority**: es lo que más se consulta de una guía, sirve en cada cambio de canal y es la base de
las historias 2 y 3.

**Independent Test**: con una lista de prueba y una guía de horarios conocidos, comprobar el programa actual
y el siguiente en las listas y en el panel, y que cambian solos al terminar un programa.

**Acceptance Scenarios**:

1. **Given** una lista que declara su guía, con la guía activada, **When** la guía termina de cargarse, **Then** cada canal
   con programación muestra en su fila el programa actual y cuánto ha transcurrido.
2. **Given** un canal en reproducción, **When** abro el panel, **Then** veo el título, la hora de comienzo y de
   fin y el avance del programa actual, y el título y la hora del siguiente.
3. **Given** un programa que termina mientras miro la lista o el panel, **When** llega su hora de fin,
   **Then** aparece el siguiente sin que yo haga nada.
4. **Given** una lista que no declara guía, **When** edito la lista e indico la dirección de una, **Then** se
   usa esa guía.
5. **Given** un canal sin programación, **When** lo veo en una lista o en el panel, **Then** aparece como hasta
   ahora, sin huecos ni mensajes de error.
6. **Given** el dispositivo sin conexión, **When** abro la aplicación, **Then** veo la programación guardada
   que siga vigente.

---

### User Story 2 - Consultar la programación de un canal (Priority: P2)

Quien ve un canal quiere saber qué emite esta noche y de qué trata. Abre su programación, recorre los
programas por días y lee la descripción del que le interesa.

**Why this priority**: aprovecha los mismos datos para planificar qué ver, pero «ahora y después» ya resuelve
el uso más frecuente.

**Independent Test**: abrir la programación de un canal desde la lista y desde la reproducción, pasar al día
siguiente y abrir la ficha de un programa, con cada forma de entrada.

**Acceptance Scenarios**:

1. **Given** un canal con programación, **When** elijo «Programación» en su menú contextual, **Then** veo sus
   programas ordenados por hora, separados por días, con el actual enfocado.
2. **Given** la programación de un canal, **When** activo un programa, **Then** veo su título, horario,
   duración y descripción, y los demás datos que traiga la guía.
3. **Given** un canal en reproducción, **When** abro y cierro su programación, **Then** el vídeo no se detiene.

---

### User Story 3 - Ver la parrilla de varios canales (Priority: P3)

Quien busca algo que ver abre la parrilla: canales en filas y horas en columnas. Se mueve por ella y, desde un
programa en emisión, pasa directamente al canal.

**Why this priority**: es la vista clásica de una guía y la más cómoda en el televisor, pero la más costosa, y
las historias 1 y 2 ya dan acceso a la misma información.

**Independent Test**: abrir la parrilla de una carpeta, avanzar tres horas, volver a «Ahora», cambiar de
carpeta y reproducir un canal, con cada forma de entrada.

**Acceptance Scenarios**:

1. **Given** una carpeta con canales, **When** pulso `G`, la tecla Guía del mando o el botón «Guía», **Then**
   veo la parrilla de esa carpeta situada en la hora actual, con una marca en este momento.
2. **Given** la parrilla, **When** me muevo con las flechas, **Then** paso de un programa a otro y de un canal
   a otro sin perder la hora, y siempre leo completos el título y el horario del programa enfocado.
3. **Given** cualquier programa, **When** lo activo, **Then** se abre su ficha; **Given** uno en emisión, **Then** la ficha
   ofrece ver su canal, y con volver a activar se reproduce.
4. **Given** la parrilla abierta durante la reproducción, **When** vuelvo atrás, **Then** regreso al vídeo, que
   ha seguido reproduciéndose.

---

### User Story 4 - Tener las mismas listas y favoritos en todos los dispositivos (Priority: P1)

Quien configuró la aplicación en el ordenador la instala en el televisor. Une los dos dispositivos con un código
y, sin escribir direcciones con el mando, encuentra allí sus listas, favoritos y grupos ocultos. Desde
entonces, lo que cambia en uno aparece en el otro.

**Why this priority**: evita la tarea más incómoda en un televisor, que es escribir direcciones, y mantener a
mano varias configuraciones.

**Independent Test**: unir un ordenador y una caja Android TV en la misma red, comprobar que el segundo recibe
los datos del primero, y añadir, reordenar y quitar un favorito en cada uno.

**Acceptance Scenarios**:

1. **Given** un dispositivo configurado y otro recién instalado, **When** los uno con el código que muestra el
   primero, **Then** el segundo recibe listas, favoritos y grupos ocultos, y puede reproducir sin configurar nada.
2. **Given** dos dispositivos unidos y en contacto, **When** añado un favorito en uno, **Then** aparece en el
   otro sin reiniciarlo.
3. **Given** dos dispositivos que ya tenían datos, **When** los uno, **Then** se conservan los de ambos; las
   listas con la misma dirección o el mismo archivo pasan a ser una sola.
4. **Given** un dispositivo sin contacto con los demás, **When** lo uso, **Then** funciona con normalidad y sus
   cambios llegan a los otros cuando recupera el contacto.
5. **Given** un dispositivo sin el código correcto, **When** intenta unirse, **Then** no recibe ningún dato.
6. **Given** un dispositivo unido, **When** elijo «Dejar de compartir», **Then** conserva una copia de sus datos y
   sus cambios ya no afectan a los demás.

---

### User Story 5 - Seguir en otro dispositivo lo que estaba viendo (Priority: P2)

Quien deja una película a medias en el salón la continúa en el dormitorio por donde iba.

**Why this priority**: es la ventaja más visible de compartir en el día a día, pero necesita la historia 4.

**Independent Test**: ver un vídeo hasta un punto conocido en un dispositivo, salir y abrirlo en otro.

**Acceptance Scenarios**:

1. **Given** una película que dejé en el minuto 42 en un dispositivo, **When** la abro en otro que ha estado en
   contacto después, **Then** continúa en ese punto con el aviso de 004.
2. **Given** un episodio terminado en un dispositivo, **When** miro la carpeta en otro, **Then** aparece «Visto».
3. **Given** un canal visto en un dispositivo, **When** abro «Vistos recientemente» en otro, **Then** está ahí.
4. **Given** el mismo vídeo en reproducción en dos dispositivos, **When** uno guarda su posición, **Then** la
   reproducción del otro no salta ni se interrumpe.

---

### User Story 6 - Saber qué versión tengo y si hay otra (Priority: P2)

Quien duda de si está al día abre «Acerca de», ve su versión y pulsa «Buscar actualizaciones». La aplicación
le dice si hay una nueva y qué cambia.

**Why this priority**: hoy hay que visitar la página de versiones y comparar a mano; además, la versión
instalada es lo primero que hace falta para informar de un fallo.

**Independent Test**: abrir la página con una versión anterior a la publicada, con la última y sin conexión, y
comprobar los tres resultados.

**Acceptance Scenarios**:

1. **Given** la aplicación abierta, **When** entro en «Acerca de» desde Ajustes, **Then** veo el emblema, la
   versión, el sistema, la licencia y dónde está el código fuente, sin que haya conexiones.
2. **Given** una versión más reciente publicada, **When** pulso «Buscar actualizaciones», **Then** veo su número,
   su fecha y sus novedades.
3. **Given** la última versión instalada, **When** pulso «Buscar actualizaciones», **Then** se me dice que estoy al día.
4. **Given** el dispositivo sin conexión, **When** pulso «Buscar actualizaciones», **Then** se me dice que no se ha
   podido comprobar y puedo reintentarlo.
5. **Given** el aviso automático activado en Ajustes, **When** arranco la aplicación y hay una versión nueva,
   **Then** aparece un aviso breve que no interrumpe la reproducción ni cambia el foco.

---

### User Story 7 - Obtener la versión nueva (Priority: P2)

Quien usa la aplicación en el móvil o en el televisor ve que hay una versión nueva, pulsa «Actualizar» y la
instala sin buscar el APK. En el PC, un enlace le lleva a la página de esa versión.

**Why this priority**: completa la historia 6; en Android, descargar e instalar un APK a mano es lo más incómodo.

**Independent Test**: con una versión anterior, actualizar un móvil y una caja Android TV desde la página y comprobar
que se conservan los datos; en Linux y Windows, comprobar que el enlace abre la página de la versión nueva.

**Acceptance Scenarios**:

1. **Given** una versión nueva en Android, **When** pulso «Actualizar», **Then** veo el tamaño y el avance de la
   descarga y, al terminar, se abre el instalador del sistema.
2. **Given** una descarga en curso, **When** la cancelo o se corta la red, **Then** sigo con la versión actual y puedo
   empezar de nuevo.
3. **Given** que Android aún no permite a la aplicación instalar paquetes, **When** pulso «Actualizar», **Then** se me
   explica y se abre el ajuste correspondiente; si no lo concedo, todo sigue igual.
4. **Given** una versión nueva en Linux o Windows, **When** pulso el enlace, **Then** se abre en el navegador la página
   de esa versión, y la aplicación no descarga nada.

---

### User Story 8 - Guardar una copia y llevarla a otro equipo (Priority: P2)

Quien va a cambiar de equipo, o quiere estar a cubierto, exporta su configuración a un archivo. Más adelante lo
importa, en el mismo equipo o en otro, y recupera sus listas, favoritos y posiciones.

**Why this priority**: protege frente a la pérdida de datos y sirve entre equipos que no comparten red, lo que la
historia 4 no cubre.

**Independent Test**: exportar en Linux, importar en un Android recién instalado y en otro con datos, y comparar los
datos de ambos con los del original.

**Acceptance Scenarios**:

1. **Given** una aplicación configurada, **When** elijo «Exportar» en Ajustes, una contraseña y dónde guardar,
   **Then** obtengo un único archivo y se me confirma lo que incluye.
2. **Given** una instalación nueva, **When** importo el archivo con su contraseña, **Then** encuentro mis listas,
   favoritos, grupos ocultos, historial, posiciones y ajustes, y puedo reproducir sin configurar nada más.
3. **Given** una instalación con datos, **When** importo un archivo, **Then** veo su fecha y contenido y elijo entre
   «Combinar» y «Sustituir» antes de que cambie nada.
4. **Given** una contraseña incorrecta o un archivo dañado, **When** intento importar, **Then** se me explica y mis
   datos quedan como estaban.

### User Story 9 - Abrir siempre una película, esté por donde esté (Priority: P1)

Quien tiene una película a medias la abre y la ve, aunque su servidor tarde en llegar a ese punto. Si prefiere
empezarla otra vez, o quitarle la marca, lo encuentra a la vista.

**Why this priority**: sin esto, una película a medias en un servidor lento no se puede volver a ver.

**Independent Test**: con un servidor de prueba que tarda 25 segundos en servir una posición avanzada, abrir un vídeo a
medias y, en otro empezado desde el principio, saltar hacia delante.

**Acceptance Scenarios**:

1. **Given** un vídeo a medias cuyo servidor tarda 25 segundos en llegar a la posición, **When** lo abro, **Then** se
   indica que sigue cargando y acaba continuando en su punto, sin error.
2. **Given** ese mismo vídeo cargando, **When** elijo «Desde el principio», **Then** se deja de esperar y empieza desde el
   comienzo.
3. **Given** un vídeo empezado desde el principio, **When** salto a un punto lejano que tarda 25 segundos, **Then** la
   reproducción sigue allí, sin error ni vuelta atrás.
4. **Given** un vídeo que no responde, **When** se agota la espera, **Then** puedo elegir «Reintentar», «Desde el
   principio» o «Volver», y la posición guardada se conserva.
5. **Given** un vídeo visto o a medias en una lista, **When** le quito la marca, **Then** desaparece la indicación y la
   próxima vez empieza desde el principio, también en los demás dispositivos.
6. **Given** un canal en directo que no responde, **When** pasan 10 segundos, **Then** falla como hasta ahora.

---

### User Story 10 - Encontrar lo mismo en todos los dispositivos (Priority: P1)

Quien deja una película en un equipo, lo cierra y abre otro encuentra la última posición, no una anterior.

**Why this priority**: una posición antigua que sustituye a la nueva hace perder el punto en todos los dispositivos.

**Independent Test**: con dos dispositivos encendidos, dejar un vídeo en uno, cerrar la aplicación al momento y abrir el
mismo vídeo en el otro nada más arrancar.

**Acceptance Scenarios**:

1. **Given** dos dispositivos en contacto, **When** cierro la aplicación en uno justo después de salir de un vídeo,
   **Then** el otro tiene la posición.
2. **Given** un dispositivo que acaba de arrancar con otro encendido, **When** abro enseguida un vídeo a medias,
   **Then** continúa en la posición más reciente de los dos.
3. **Given** que no hay otro dispositivo en contacto, **When** arranco, abro un vídeo o cierro, **Then** la aplicación
   no se retrasa más de lo indicado en FR-059 y FR-060.
4. **Given** dos equipos que no se encuentran, **When** la búsqueda no da resultado, **Then** se indica el puerto que hay
   que permitir en el cortafuegos.

---

### Edge Cases

**Vídeos lentos y sincronización**

- **Servidor que admite una sola conexión**: la anterior se cierra antes de pedir otra posición.
- **Servidor que no permite saltar**: rige 004 (FR-019): se avisa y no se espera el plazo largo.
- **Volver, o elegir otro vídeo, durante la espera**: se cancela al instante.
- **Posición más reciente que llega con el vídeo ya en marcha**: la reproducción no salta (FR-033).
- **Vídeo abierto con una posición antigua y visto menos de 30 segundos**: no sustituye a la más reciente
  (004, FR-016).
- **Desmarcar un vídeo en un dispositivo sin contacto**: se aplica en los demás al recuperarlo (FR-030).

**Guía**

- **Guía inaccesible, dañada o que no es una guía**: se conserva la anterior mientras siga vigente y se indica el
  fallo en la pantalla de la lista. La lista y la reproducción no se ven afectadas.
- **Guía incompleta o cortada**: se aprovechan los programas válidos.
- **Guía enorme** (miles de canales y varias semanas): solo se conservan los canales de la lista y el periodo
  de FR-008; el uso normal no se ralentiza. Los límites se aplican a lo que queda tras ese filtro.
- **Lista que nunca se actualiza** (lo normal en las de archivo): su guía se renueva igualmente.
- **Lista guardada antes de esta versión**: su guía se detecta cuando la lista vuelve a cargarse. Si no se actualiza nunca, la
  pantalla de la lista indica que hay que pulsar «Actualizar ahora».
- **Guía caducada**: los canales aparecen sin programación, nunca con programas que ya han terminado.
- **Programas solapados**: manda el que empezó más tarde. **Huecos**: se muestran como «Sin información».
- **Programa sin hora de fin**: termina cuando empieza el siguiente; si no hay otro, no se muestra.
- **Cambio de hora o de zona horaria**: las horas se muestran en la hora local del dispositivo y el día del
  cambio no hay programas repetidos ni perdidos.
- **Varios canales con el mismo identificador** (HD, SD): todos muestran la misma programación.
- **Retroceso o pausa en un directo** (003): se muestra el programa correspondiente al momento que se está viendo.
- **Vídeos** (004): no muestran programación.
- **Reloj del dispositivo mal puesto**: la programación aparece desplazada; no se intenta corregir.

**Datos compartidos**

- **El mismo elemento cambiado en dos dispositivos sin contacto**: gana el cambio más reciente. Los cambios sobre
  elementos distintos se conservan todos.
- **Lista borrada en un dispositivo y modificada en otro**: gana el borrado, y la confirmación avisa de que
  se borrará en todos.
- **Elemento borrado en un dispositivo antes de unirse y presente en el otro**: se conserva y aparece en ambos. Los borrados
  solo se propagan desde la unión. Lo mismo ocurre al volver a un grupo que se dejó.
- **Relojes desajustados entre dispositivos**: ningún cambio hecho tras recibir otro puede perder frente a él.
- **Listas con el mismo nombre y distinto origen al unir**: se conservan ambas y una recibe un nombre distinto.
- **Lista de archivo cuyo dispositivo de origen se retira o pierde el archivo**: los demás conservan su última copia y
  pueden asignarle otro archivo; el dispositivo que lo hace pasa a ser el de origen.
- **«Actualizar ahora» en una lista de archivo recibida**: se pide la copia al dispositivo de origen; si no
  está en contacto, se indica y se mantiene la actual.
- **Dispositivos que nunca coinciden con la aplicación abierta**: no se ponen al día; la pantalla de compartir
  muestra el último contacto con cada uno.
- **Red que impide que los dispositivos se vean** (red de invitados, cortafuegos): se indica que no se
  encuentra el otro dispositivo y qué comprobar.
- **Cambio de dirección de un dispositivo en la red**: se le vuelve a encontrar sin unirlo de nuevo.
- **Dispositivos con versiones distintas**: si no se entienden, no intercambian datos y se indica cuál hay que
  actualizar; ninguno pierde nada.
- **Corte de red durante el intercambio**: ningún dispositivo queda con datos a medias; se reanuda después.
- **Código equivocado varias veces o caducado**: hay que generar otro.
- **Dispositivo perdido o vendido**: se puede retirar desde cualquiera de los demás. Deja de recibir cambios, pero
  conserva lo que ya tenía, y se advierte de ello.
- **Lista que se está reproduciendo y se borra en otro dispositivo**: la reproducción sigue hasta que se salga.

**Copia de seguridad**

- **Contraseña olvidada**: el archivo no se puede recuperar; se advierte al exportar.
- **Archivo de una versión más reciente que no se entiende**: no se importa y se pide actualizar la aplicación.
- **Archivo que no es una copia de TolochaIPTV**: se indica, sin pedir la contraseña.
- **Corte o cierre durante la importación**: quedan los datos anteriores o los importados, nunca una mezcla a medias.
- **Lista de archivo de más de 64 MB**: no se envía a otros dispositivos ni se incluye su contenido en la copia; se indica cuál es.
- **Copia de más de 1 GB**: no se exporta y se explica, para no crear un archivo que luego no se pueda importar.
- **Sin espacio o sin permiso al exportar**: se explica y no queda un archivo incompleto.
- **«Combinar» con elementos borrados después de la copia**: vuelven a aparecer, porque el usuario pide recuperarlos. Una
  lista borrada vuelve como lista nueva, con sus favoritos y posiciones, también si se había borrado en todo el grupo.
- **Importar en un dispositivo que comparte datos**: «Combinar» llega a todo el grupo, y se avisa; «Sustituir» exige
  dejar de compartir antes.
- **Importar mientras se reproduce**: se detiene la reproducción, tras avisar, solo si se elige «Sustituir».
- **Televisor sin selector de archivos**: se indica y se propone unir el dispositivo con un código (historia 4).

**Versiones**

- **Versión instalada más reciente que la publicada**: se indica que no hay ninguna más nueva.
- **Versión de prueba o borrador**: no se ofrece.
- **Servicio de versiones con límite de consultas o respuesta inesperada**: se trata como «no se ha podido comprobar».
- **Versión nueva sin APK**: en Android se indica y se ofrece el enlace.
- **APK dañado o de otra firma**: no se abre el instalador, se borra el archivo y se explica.
- **Sin espacio para la descarga**: se indica cuánto falta y no queda ningún archivo a medias.
- **PC sin navegador disponible**: se muestra la dirección para poder copiarla.

## Requirements *(mandatory)*

### Functional Requirements

**A. Obtener la guía**

- **FR-001**: Los usuarios DEBEN poder elegir en cada lista entre la guía que esta declare, otra dirección o ninguna. Al
  añadir una lista, el formulario DEBE mostrar la opción «Usar la guía de la lista», marcada, antes de guardar. En las listas
  que ya existían, el sistema DEBE ofrecer una vez activar la guía detectada. Antes de esa elección NO PUEDE descargarla.
- **FR-002**: El sistema DEBE admitir guías en formato XMLTV, comprimidas o sin comprimir.
- **FR-003**: Con la guía activada, el sistema DEBE renovar la de la lista activa mientras se usa la aplicación,
  como mucho una vez al día y sea cual sea la política de actualización de la lista, y siempre que el usuario pulse
  «Actualizar ahora». Con la guía desactivada NO PUEDE descargarla.
- **FR-004**: Cargar la guía NO PUEDE retrasar la aparición de los canales, el cambio de canal ni la interfaz.
- **FR-005**: El sistema DEBE asociar cada canal con la guía por su identificador en la lista y, si no lo tiene o no
  aparece en la guía, por el nombre normalizado de 001 (FR-034). Si el nombre corresponde a varios canales
  de la guía, no se asocia ninguno.
- **FR-006**: Un fallo de la guía DEBE mostrarse con su motivo en la pantalla de la lista y NO PUEDE
  sustituir una guía guardada válida.
- **FR-007**: La dirección de la guía DEBE recibir la misma protección que la de la lista: almacén seguro si tiene
  credenciales y enmascarada en pantalla y registros (001, FR-045 y FR-046).
- **FR-008**: El sistema DEBE guardar la programación desde 24 horas antes hasta 7 días después, si la guía la
  incluye, para usarla sin conexión, y borrar la que quede fuera. Al borrar una lista se borra su guía.

**A. Mostrar la guía**

- **FR-009**: La pantalla principal, la búsqueda, los favoritos, los vistos recientemente y la lista lateral
  DEBEN mostrar en cada canal con programación el programa actual y su avance.
- **FR-010**: El panel de reproducción DEBE mostrar el programa actual, con horario y avance, y el siguiente.
- **FR-011**: El programa actual DEBE actualizarse solo, con un retraso máximo de 30 segundos.
- **FR-012**: Los usuarios DEBEN poder ver la programación de un canal desde su menú contextual y durante la
  reproducción, y la ficha de cada programa.
- **FR-013**: El sistema DEBE ofrecer una parrilla de la carpeta actual, con cambio de carpeta, salto a «Ahora» y
  desplazamiento por todo el periodo guardado. Los grupos ocultos no aparecen.
- **FR-014**: La parrilla DEBE abrirse con `G`, con la tecla Guía del mando y con un botón visible, tanto en la
  navegación como durante la reproducción, sin detener el vídeo.
- **FR-015**: Activar un programa DEBE abrir su ficha; si está en emisión, esta DEBE ofrecer ver su canal, con el foco en esa
  opción. Si no hay información del momento presente, se reproduce el canal.
- **FR-016**: Las horas DEBEN mostrarse en la zona horaria del dispositivo y con el formato del idioma elegido.
- **FR-017**: El programa actual y el momento presente NO PUEDEN indicarse solo con el color.

**B. Unir dispositivos**

- **FR-018**: Compartir DEBE estar desactivado por defecto. Sin activarlo, la aplicación no busca otros
  dispositivos ni es visible para ellos.
- **FR-019**: Los dispositivos DEBEN intercambiar los datos por conexión directa entre ellos en la red doméstica,
  mientras tengan la aplicación abierta, sin servidor, carpeta compartida ni servicios de terceros. Los del grupo
  DEBEN encontrarse solos, sin que el usuario escriba direcciones de red.
- **FR-020**: Los usuarios DEBEN poder unir un dispositivo con un código corto, que se pueda teclear con el mando,
  válido durante 10 minutos, para una sola unión y anulado tras 5 intentos fallidos.
- **FR-021**: El sistema DEBE mostrar los dispositivos del grupo, con su nombre y el último contacto, y permitir
  cambiar el nombre del propio, retirar cualquiera y dejar de compartir.
- **FR-022**: El sistema DEBE admitir al menos 5 dispositivos por grupo, de cualquiera de las plataformas.

**B. Qué se comparte**

- **FR-023**: El sistema DEBE compartir, de cada lista: nombre, dirección o archivo, User-Agent,
  Referer, política de actualización, dirección de la guía, favoritos y su orden, grupos ocultos, historial,
  progreso de los vídeos y pistas elegidas. Se comparte todo siempre: no hay opción de excluir una parte.
- **FR-024**: De una lista de archivo, los demás dispositivos DEBEN recibir una copia de su contenido, renovada cuando
  la lista se actualiza en el dispositivo de origen, que es el que tiene el archivo. La ruta del archivo no se
  comparte. El idioma, el canal de arranque, la lista activa, el contenido descargado de las listas con dirección,
  los logotipos y la guía son propios de cada dispositivo.
- **FR-025**: Los datos, incluidas las credenciales, DEBEN viajar cifrados y solo entre dispositivos del grupo.
  En cada dispositivo rige 001 (FR-046).
- **FR-026**: Antes de compartir por primera vez, el sistema DEBE explicar que se incluyen las direcciones con sus
  credenciales y lo que se ha visto, y pedir confirmación.

**B. Mantener los datos al día**

- **FR-027**: Cada dispositivo DEBE conservar una copia completa y funcionar sin contacto con los demás.
- **FR-028**: Con los dispositivos en contacto (en la misma red y con la aplicación abierta),
  un cambio DEBE llegar a los demás sin intervención; los hechos sin contacto, al recuperarlo.
- **FR-029**: Los cambios sobre elementos distintos DEBEN conservarse todos; sobre el mismo elemento prevalece el
  más reciente. Cada favorito, grupo oculto, entrada de historial y progreso de vídeo es un elemento.
- **FR-030**: Los borrados DEBEN propagarse y NO PUEDEN deshacerse porque otro dispositivo vuelva tras un tiempo sin
  contacto. «Borrar historial» y borrar una lista DEBEN advertir de que afectan a todo el grupo.
- **FR-031**: Al unir dispositivos con datos, el sistema DEBE combinarlos sin perder ninguno, sin tener en cuenta lo que
  cada uno hubiera borrado antes de unirse, y reconocer como la
  misma lista las que tengan la misma dirección o, si son de archivo, el mismo contenido.
- **FR-032**: El sistema DEBE mostrar si los datos están al día, pendientes o con un problema, y su motivo, y
  permitir intercambiarlos en ese momento. Un fallo NO PUEDE interrumpir el uso ni la reproducción.
- **FR-033**: Recibir cambios NO PUEDE mover el foco, detener la reproducción ni modificar lo que el usuario está
  editando.

**C. Acerca de**

- **FR-034**: El sistema DEBE ofrecer una página «Acerca de», accesible desde Ajustes, con el emblema, la versión, el
  sistema, la licencia, los componentes de terceros incluidos y las direcciones del
  proyecto y de su código fuente.
- **FR-035**: Abrir la página NO PUEDE provocar conexiones.

**C. Versión nueva**

- **FR-036**: Los usuarios DEBEN poder comprobar si hay una versión nueva con una acción explícita. El sistema DEBE
  distinguir entre versión nueva, aplicación al día y comprobación fallida, y mostrar cuándo se comprobó.
- **FR-037**: Los usuarios DEBEN poder activar en Ajustes una comprobación automática al arrancar, desactivada por
  defecto y limitada a una al día. Solo avisa si hay una versión nueva, y una vez por versión.
- **FR-038**: La comprobación DEBE consultar únicamente el sitio donde el proyecto publica sus versiones y NO PUEDE
  enviar datos del usuario, de sus listas ni un identificador del dispositivo.
- **FR-039**: De una versión nueva, el sistema DEBE mostrar número, fecha y novedades.

**C. Descarga**

- **FR-040**: En Linux y Windows, el sistema DEBE ofrecer un enlace que abra la página de la versión nueva y NO
  descarga ni instala nada.
- **FR-041**: En Android, móvil y TV, el sistema DEBE ofrecer «Actualizar», que descarga el APK mostrando tamaño y
  avance, permite cancelar, comprueba que está completo y tiene la misma firma que la aplicación instalada, y abre
  el instalador del sistema. NO PUEDE iniciarse sin esa acción, y el archivo se borra cuando ya no hace falta.
- **FR-042**: La actualización DEBE conservar todos los datos del usuario.

**D. Copia de seguridad**

- **FR-044**: Los usuarios DEBEN poder exportar desde Ajustes la configuración a un único archivo, en la ubicación que
  elijan, e importarla en cualquier plataforma, sin conexión y sin que otro dispositivo participe.
- **FR-045**: El archivo DEBE incluir todas las listas con los datos de FR-023, el contenido de las de archivo, y los
  ajustes: idioma, canal de arranque y lista activa. NO incluye el contenido descargado de las listas con dirección,
  los logotipos, la guía ni la pertenencia a un grupo de dispositivos.
- **FR-046**: El archivo DEBE ir cifrado con una contraseña de al menos 8 caracteres que elige el usuario, porque
  contiene credenciales. La aplicación NO guarda la contraseña y DEBE advertir de que sin ella no hay recuperación.
- **FR-047**: Antes de importar, el sistema DEBE mostrar la fecha, el nombre del dispositivo de origen y el número de
  listas y favoritos, y pedir confirmación.
- **FR-048**: Si ya hay datos, el sistema DEBE ofrecer «Combinar», opción por defecto, que sigue FR-029 y FR-031 y
  conserva los ajustes actuales, y «Sustituir», que advierte de que se borrarán los datos actuales.
- **FR-049**: Una importación DEBE completarse entera o no cambiar nada.
- **FR-050**: Las credenciales importadas DEBEN guardarse según 001 (FR-046) y NO PUEDEN aparecer en pantalla ni en los
  registros.
- **FR-051**: Una versión de la aplicación DEBE poder importar los archivos exportados por versiones anteriores.

**Común**

- **FR-043**: La guía de uso, la tabla de teclas y el apartado de privacidad DEBEN recoger las funciones nuevas
  y las conexiones que realizan.

**E. Correcciones tras probar la 0.5.0**

- **FR-064**: Durante la reproducción, «Información» DEBE mostrar la ficha del programa que se está viendo, con acceso a la
  información técnica (003, FR-020). Sin programa que mostrar, DEBE mostrar directamente la técnica.
- **FR-063**: Para continuar o saltar a un punto de un vídeo, el sistema DEBE pedir los datos desde ese punto y NO PUEDE
  descargar todo lo anterior, siempre que el servidor y el formato lo permitan. En saltos de más de un minuto PUEDE
  empezar en el fotograma clave anterior.
- **FR-052**: Al abrir un vídeo o reconectar con él, el sistema DEBE esperar hasta 60 segundos a la primera imagen. Los
  canales en directo mantienen los 10 segundos de 001 (FR-019), que este requisito modifica solo para los vídeos.
- **FR-053**: Si la espera pasa de 5 segundos, el sistema DEBE indicar que sigue cargando y ofrecer «Desde el principio»
  (si hay una posición guardada) y «Volver».
- **FR-054**: Un salto dentro de un vídeo DEBE disponer del mismo plazo que FR-052, sin que la espera cuente como corte ni
  gaste los reintentos de 004 (FR-019).
- **FR-055**: Si se agota el plazo, el sistema DEBE conservar la posición guardada y ofrecer «Reintentar», «Desde el
  principio» y «Volver».
- **FR-056**: Al continuar un vídeo a medias, el sistema DEBE ofrecer «Desde el principio» con un botón visible y
  enfocable durante el aviso de continuación, además de lo previsto en 004 (FR-017).
- **FR-057**: Los usuarios DEBEN poder quitar la marca de un vídeo visto o a medias desde todas las listas de 004
  (FR-021), y la acción DEBE poder descubrirse sin conocer el menú contextual, también con el mando y en pantalla
  táctil.
- **FR-058**: Quitar la marca DEBE borrar el progreso en todos los dispositivos del grupo.
- **FR-059**: Al arrancar con compartir activado, el sistema DEBE ponerse al día con los dispositivos en contacto sin
  retrasar la interfaz. Si se abre un vídeo antes de terminar, DEBE esperar como mucho 2 segundos a su posición
  más reciente.
- **FR-060**: Al cerrar la aplicación o pasar a segundo plano, el sistema DEBE enviar los cambios pendientes y esperar
  su confirmación como mucho 2 segundos, con la ventana ya cerrada en PC. Sin dispositivos en contacto no espera.
- **FR-061**: El sistema DEBE sincronizar también al salir de un vídeo, al pausarlo y antes de abrir otro.
- **FR-062**: Si la búsqueda de dispositivos no encuentra ninguno en 10 segundos, el sistema DEBE sugerir qué comprobar e
  indicar el puerto 47853, UDP y TCP, en los dos equipos. La documentación DEBE decir lo mismo.

### Key Entities

- **Guía**: programación asociada a una lista; dirección, última actualización correcta y resultado del
  último intento.
- **Programa**: emisión de un canal con título, comienzo y fin, y, si constan, subtítulo, descripción, categoría,
  temporada y episodio.
- **Dispositivo**: instalación con nombre propio, plataforma, versión y último contacto.
- **Grupo de dispositivos**: conjunto que comparte datos; un dispositivo pertenece como máximo a uno.
- **Cambio**: alta, modificación o borrado de un elemento compartido, con el dispositivo y el momento.
- **Copia de seguridad**: archivo cifrado con las listas, los datos personales y los ajustes de un dispositivo en un
  momento dado, con su fecha, el nombre del dispositivo y la versión de la aplicación.
- **Versión publicada**: número, fecha, novedades, página y, para Android, el APK con su tamaño.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: El 100 % de las acciones de esta especificación se completan con ratón o toque, solo con teclado y solo
  con el mando.
- **SC-002**: En una lista de prueba cuyos canales llevan identificador, al menos el 95 % de los que figuran en la
  guía muestran la programación correcta, y ninguno la de otro canal.
- **SC-003**: Una guía de 5.000 canales y 7 días está disponible en menos de 60 segundos desde su descarga en la
  caja Android TV de referencia, sin que la interfaz baje de 60 imágenes por segundo.
- **SC-004**: La programación de un canal y la parrilla de una carpeta de 500 canales se abren en menos de 500 ms, y
  la parrilla se recorre a 60 imágenes por segundo.
- **SC-005**: Con 50.000 canales y la guía cargada, el arranque sigue por debajo de 1 segundo, el cambio de canal por
  debajo de 1,5 segundos, y la memoria propia por debajo de 180 MB en reposo y 250 MB en reproducción.
- **SC-006**: Un usuario une un televisor recién instalado y empieza a ver un canal en menos de 2 minutos, solo
  con el mando.
- **SC-007**: Con los dispositivos en contacto, el 95 % de los cambios llega a los demás en menos de 30 segundos.
- **SC-008**: En una batería de 100 cambios repartidos entre 3 dispositivos, con y sin contacto, los tres acaban con
  los mismos datos y no se pierde ningún cambio sobre elementos distintos.
- **SC-009**: En ninguna prueba un dispositivo ajeno al grupo obtiene una dirección, una credencial u otro dato
  compartido, ni aparecen credenciales en los registros.
- **SC-010**: Con todo en su configuración inicial, no hay ninguna conexión hacia otros dispositivos ni hacia el sitio
  de versiones.
- **SC-011**: La comprobación de versión muestra un resultado, correcto o fallido, en menos de 10 segundos.
- **SC-012**: En un móvil y en una caja Android TV, la actualización se completa desde la aplicación, en el televisor
  solo con el mando, y conserva el 100 % de los datos. En Linux y Windows, el enlace abre siempre la página de la
  versión anunciada.

- **SC-013**: Tras exportar e importar en una instalación vacía, en todas las combinaciones de Linux, Windows y Android,
  se recupera el 100 % de los datos de FR-045.
- **SC-014**: Exportar o importar 10 listas con 1.000 favoritos y 2.000 posiciones cada una tarda menos de 10 segundos
  en la caja Android TV de referencia, sin bloquear la interfaz.
- **SC-015**: En 20 importaciones interrumpidas o con archivos dañados no se pierde ni altera ningún dato, y en el
  archivo exportado no se encuentra ninguna dirección ni credencial legible.

- **SC-016**: Con un servidor que tarda 25 segundos en servir cada posición, 20 de 20 aperturas de vídeos a medias y 20 de
  20 saltos hacia delante acaban reproduciendo en el punto pedido.
- **SC-017**: En 20 cierres inmediatos tras salir de un vídeo, con otro dispositivo en contacto, este tiene la última
  posición las 20 veces.

## Assumptions

- Las prioridades son relativas a cada bloque. Todo sale en la 0.5.0; el orden de trabajo lo fija el plan.
- Se comparten datos entre los dispositivos de una misma persona u hogar; no hay perfiles ni permisos, y
  todos ven el mismo historial y las mismas posiciones.
- «Base de datos o configuración compartida» se entiende como mantener iguales los datos personales en
  todos los dispositivos, cada uno con su copia. Una única base de datos remota impediría el uso sin conexión
  que exige la constitución (principio IX).
- Las credenciales se comparten porque, sin ellas, la mayoría de las listas no funcionarían en el otro dispositivo.
- La guía declarada por la lista se descarga por formar parte de esa lista, igual que sus logotipos. La
  activa el usuario al guardar la lista o al aceptar el ofrecimiento (FR-001), y con ello configura su renovación diaria
  (constitución, principio VII).
- La comprobación automática de versiones está desactivada por defecto por el principio VII de la constitución.
- Las versiones se publican en la página de versiones del proyecto, con las novedades solo en español.
- La actualización desde la aplicación exige que ambas versiones estén firmadas con la clave del proyecto; una
  compilación de prueba debe reinstalarse a mano.
- El proyecto no proporciona ni sugiere guías, del mismo modo que no proporciona listas.
- Hacen falta guías de prueba generadas (normal, enorme, dañada y con cambio de hora) y un sitio de versiones simulado.
- Depende de 001 (identidad, credenciales y actualización), 003 (panel y lista lateral) y 004 (progreso).
- La contraseña de la copia es obligatoria: un archivo legible con credenciales incumpliría el principio VII de la
  constitución.
- **Fuera de alcance**: copias automáticas o programadas, exportar a formato M3U, recordatorios, grabación, ver programas ya emitidos (catch-up), búsqueda de programas,
  corrección manual de horas o de la asociación de canales, imágenes de los programas, acceso Xtream Codes, perfiles
  de usuario, manejar un dispositivo desde otro, compartir fuera de la red doméstica o con la aplicación cerrada,
  descarga del paquete desde la aplicación en PC, actualización sin intervención del usuario y publicación en tiendas de aplicaciones.
