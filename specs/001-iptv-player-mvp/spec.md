# Feature Specification: Reproductor IPTV TolochaIPTV — MVP

**Feature Branch**: `001-iptv-player-mvp`

**Created**: 2026-12-20

**Status**: Draft

**Input**: User description: "Reproductor IPTV 'TolochaIPTV' — MVP. Aplicación para ver canales de
televisión por internet a partir de listas M3U/M3U8 que el usuario ya posee, en Linux y Android
(incluido Android TV), manejable con ratón, teclado o mando a distancia. Extremadamente rápida y
ligera incluso con listas de decenas de miles de canales, y tan sencilla que se use sin
aprendizaje." (descripción completa con historias, requisitos transversales, casos límite,
criterios de éxito y exclusiones aportada por el usuario).

## Clarifications

### Session 2026-12-20

- Q: ¿Qué protocolos de stream debe reproducir el MVP? → A: HTTP/HTTPS progresivo, HLS y
  MPEG-TS sobre HTTP; cualquier otro protocolo se muestra como "Formato no soportado".
- Q: ¿Debe el MVP respetar las cabeceras HTTP por canal (User-Agent, Referer) que traen las
  listas? → A: Sí, User-Agent y Referer por canal y, como valor por defecto, por lista; no se
  admiten otras cabeceras ni cookies.
- Q: Al actualizar una lista, ¿cómo se reconoce que un canal es el mismo? → A: Por tvg-id si
  existe y es único en la lista; si no, por nombre normalizado sin mayúsculas, acentos ni
  sufijos de calidad, desempatando por grupo y orden.
- Q: ¿Cuánto esperar a que arranque un stream y cuántos reintentos tras un corte? → A: 10 s de
  espera de arranque; 3 reintentos con espera creciente (1, 2 y 4 s).
- Q: Sin almacén seguro del sistema, ¿cómo se guardan las URLs con credenciales? → A: En un
  archivo local legible solo por el usuario propietario, con un aviso único que explica el
  riesgo.
- Q: ¿Qué aspecto visual debe tener la aplicación? → A: Debe evocar el pinar de la sierra de
  Tolocha y pertenecer a la misma familia visual que TolochaRadio (paleta pino/ocre/musgo, tema
  oscuro, emblema de sierra); tokens en `docs/identidad-visual.md` (principio X).

## User Scenarios & Testing *(mandatory)*

**Usuarios**: personas con una o varias listas IPTV propias que quieren verlas en el portátil, en
el PC del salón o en una TV box, sin interfaces recargadas ni lentitud.

**Formas de entrada**: en todas las historias, "activar" significa clic de ratón, toque en
pantalla táctil, Enter en teclado u OK en el mando; "volver" significa Esc, botón Atrás del mando o
del sistema, o el botón visible equivalente. Cada escenario de aceptación se considera superado
solo si se cumple con las tres formas de entrada (ratón, solo teclado y mando D-pad).

### User Story 1 - Añadir y ver una lista (Priority: P1)

El usuario añade una lista indicando una URL o un archivo local y le da un nombre. La aplicación
la obtiene, la procesa y muestra sus canales organizados por grupos. Si algunas entradas tienen
errores, se cargan las válidas y se informa de cuántas se ignoraron, sin bloquear.

**Why this priority**: sin una lista cargada no existe ninguna otra funcionalidad; es la puerta
de entrada del producto.

**Independent Test**: en una instalación limpia, añadir una lista de prueba (por URL y por
archivo) y comprobar que aparecen sus grupos y canales; repetir con una lista con entradas
defectuosas y comprobar el aviso de entradas ignoradas.

**Acceptance Scenarios**:

1. **Dado** que no hay ninguna lista, **cuando** abro la aplicación, **entonces** veo una
   pantalla de bienvenida con una única acción destacada para añadir una lista.
2. **Dado** el formulario de alta, **cuando** introduzco una URL válida y un nombre y confirmo,
   **entonces** veo el progreso de la carga y, al terminar, los grupos de la lista.
3. **Dado** el formulario de alta, **cuando** elijo un archivo local M3U/M3U8 y confirmo,
   **entonces** la lista se carga igual que desde URL.
4. **Dado** que dejo el nombre vacío, **cuando** confirmo, **entonces** se propone un nombre
   derivado del origen (nombre de archivo o dominio de la URL) que puedo aceptar o cambiar.
5. **Dado** una lista con 50.000 entradas de las que 37 están mal formadas, **cuando** se carga,
   **entonces** se muestran las entradas válidas y un aviso no bloqueante "Se ignoraron 37
   entradas no válidas".
6. **Dado** una URL inaccesible o un archivo que no es una lista M3U, **cuando** confirmo,
   **entonces** veo un mensaje claro con la causa (sin conexión, no encontrada, formato no
   reconocido, lista vacía) y puedo corregir el origen sin perder lo escrito.

---

### User Story 2 - Navegar y reproducir (Priority: P1)

El usuario navega Grupos → Canales y reproduce un canal con una sola activación. En pantalla
completa cambia de canal dentro del grupo actual, salta por número y vuelve a la lista sin perder
la posición. Si un canal falla, lo sabe con claridad y puede pasar al siguiente.

**Why this priority**: ver canales es el propósito de la aplicación; junto con la historia 1
forma el producto mínimo utilizable.

**Independent Test**: con una lista cargada, recorrer grupos y canales, reproducir, hacer zapping,
saltar por número, provocar un canal caído y volver a la lista, verificando cada paso con ratón,
teclado y mando.

**Acceptance Scenarios**:

1. **Dado** la vista de grupos, **cuando** activo un grupo, **entonces** veo sus canales, cada
   uno con su nombre y su logo (o un marcador genérico si no tiene o está roto).
2. **Dado** un canal con foco, **cuando** lo activo, **entonces** empieza a reproducirse a
   pantalla completa y aparece brevemente el panel superpuesto con canal, grupo y estado
   ("Cargando…" y después "Reproduciendo").
3. **Dado** que estoy reproduciendo, **cuando** pulso flecha arriba/abajo, Canal+/Canal- del
   mando o giro la rueda del ratón, **entonces** se reproduce el canal anterior/siguiente del
   grupo actual (con paso circular al llegar al final o al principio) y el panel lo indica.
4. **Dado** que estoy reproduciendo o en la lista, **cuando** tecleo un número de canal,
   **entonces** veo el número que voy escribiendo y, tras confirmar o tras una breve pausa sin
   teclear, salto a ese canal; si no existe, se indica "Canal no encontrado" y sigo donde estaba.
5. **Dado** que estoy reproduciendo, **cuando** pulso volver, **entonces** regreso a la lista
   con el foco en el canal que estaba viendo y el desplazamiento conservado.
6. **Dado** un canal cuyo stream no arranca o falla, **cuando** se agota el intento de
   reproducción, **entonces** veo "No se puede reproducir este canal" con la causa resumida y
   opciones para reintentar o pasar al siguiente; la aplicación sigue respondiendo en todo momento.
7. **Dado** que la red se pierde durante la reproducción, **cuando** ocurre, **entonces** el
   panel muestra "Reconectando…", se reintenta hasta 3 veces (FR-020) y, si no se recupera,
   se muestra el error del escenario 6.
8. **Dado** la segunda vez que abro un grupo, **cuando** se muestran los canales, **entonces**
   los logos ya vistos aparecen sin volver a descargarse.

---

### User Story 3 - Buscar (Priority: P1)

El usuario abre la búsqueda con una tecla o un botón visible y los resultados aparecen mientras
escribe, en toda la lista o dentro del grupo actual. La búsqueda ignora mayúsculas y acentos y
tolera pequeñas erratas.

**Why this priority**: con decenas de miles de canales, navegar sin buscar no es viable; es
imprescindible para la experiencia del MVP.

**Independent Test**: con la lista de 50.000 canales cargada, abrir la búsqueda con cada forma de
entrada, escribir consultas con mayúsculas, sin acentos y con una errata, y comprobar resultados
inmediatos y correctos, cambiando el ámbito entre lista completa y grupo actual.

**Acceptance Scenarios**:

1. **Dado** cualquier vista de lista, **cuando** pulso "/" o activo el botón de búsqueda visible,
   **entonces** se abre el campo de búsqueda con el foco en él (en TV, con teclado en pantalla).
2. **Dado** el campo abierto, **cuando** escribo cada carácter, **entonces** los resultados se
   actualizan sin retardo perceptible y sin bloquear la escritura.
3. **Dado** un canal "Telemadrid HD", **cuando** busco "TELEMADRID", "telemadrid" o "telemadri",
   **entonces** aparece entre los resultados; **dado** "Antena 3 Andalucía", **cuando** busco
   "andalucia", **entonces** aparece.
4. **Dado** una errata de un carácter (por ejemplo "telemafrid"), **cuando** busco, **entonces**
   el canal aparece entre los resultados, ordenado detrás de las coincidencias exactas.
5. **Dado** que estoy dentro de un grupo, **cuando** abro la búsqueda, **entonces** puedo elegir
   el ámbito "Este grupo" o "Toda la lista", y los resultados respetan el ámbito elegido.
6. **Dado** un resultado con foco, **cuando** lo activo, **entonces** se reproduce y el zapping
   posterior recorre el grupo al que pertenece ese canal.
7. **Dado** una consulta sin coincidencias, **cuando** termino de escribir, **entonces** veo
   "Sin resultados" y puedo seguir editando o volver.

---

### User Story 4 - Favoritos (Priority: P2)

El usuario marca y desmarca canales como favoritos desde la lista o durante la reproducción. Los
favoritos forman un grupo especial al principio, reordenable, que se conserva aunque la lista se
actualice y cambien las URLs de los canales.

**Why this priority**: acelera el uso diario, pero el producto es utilizable sin él.

**Independent Test**: marcar varios canales, reordenarlos, actualizar la lista con una versión
cuyas URLs han cambiado y comprobar que los favoritos persisten en el mismo orden.

**Acceptance Scenarios**:

1. **Dado** un canal con foco en la lista o en reproducción, **cuando** uso la acción de
   favorito (tecla dedicada, menú contextual u opción del mando), **entonces** el canal se marca o
   desmarca y se ve un indicador en el canal.
2. **Dado** al menos un favorito, **cuando** veo los grupos, **entonces** "Favoritos" aparece el
   primero; si no hay favoritos, no se muestra o se muestra vacío con una pista de cómo añadirlos.
3. **Dado** el grupo Favoritos, **cuando** muevo un canal arriba o abajo (arrastrar con ratón o
   acción "Mover" con teclado/mando), **entonces** el nuevo orden se conserva entre sesiones.
4. **Dado** un favorito, **cuando** la lista se actualiza y su URL cambia pero el canal sigue
   identificándose (ver FR-034), **entonces** sigue siendo favorito y conserva su posición.
5. **Dado** un favorito que ya no existe tras actualizar, **cuando** veo Favoritos, **entonces**
   aparece marcado como "No disponible" en lugar de desaparecer, y puedo eliminarlo.

---

### User Story 5 - Historial (Priority: P2)

Un grupo "Vistos recientemente" muestra los últimos canales reproducidos, el más reciente primero,
y al abrir la aplicación se puede retomar el último canal con una sola acción.

**Why this priority**: comodidad de uso frecuente; no imprescindible para el primer uso.

**Independent Test**: reproducir varios canales, cerrar y reabrir la aplicación, verificar el
orden del historial y retomar el último canal con una sola activación.

**Acceptance Scenarios**:

1. **Dado** que he reproducido A, luego B, luego A, **cuando** abro "Vistos recientemente",
   **entonces** veo A y después B, sin duplicados.
2. **Dado** un historial no vacío, **cuando** abro la aplicación, **entonces** veo una acción
   destacada "Continuar: <canal>" que con una sola activación reproduce el último canal.
3. **Dado** el historial, **cuando** uso "Borrar historial", **entonces** se vacía tras
   confirmar.

---

### User Story 6 - Varias listas (Priority: P2)

El usuario gestiona varias listas (añadir, renombrar, editar origen, actualizar manualmente,
eliminar), cambia de lista activa desde un selector siempre accesible y configura la
actualización automática de cada una. Favoritos e historial son propios de cada lista.

**Why this priority**: necesario para usuarios con varias suscripciones, pero el caso de una sola
lista ya aporta valor completo.

**Independent Test**: añadir dos listas, alternar entre ellas, comprobar que favoritos e
historial son independientes, actualizar una durante la reproducción sin cortes y eliminar la
lista activa.

**Acceptance Scenarios**:

1. **Dado** varias listas, **cuando** abro el selector de listas (accesible desde cualquier vista
   de navegación), **entonces** veo todas con su nombre, fecha de última actualización y estado, y
   puedo activar otra.
2. **Dado** una lista, **cuando** la renombro o edito su origen, **entonces** el cambio se guarda;
   editar el origen provoca una actualización.
3. **Dado** una lista, **cuando** pido "Actualizar ahora" mientras reproduzco un canal,
   **entonces** la reproducción no se interrumpe y, al terminar, la lista refleja el nuevo
   contenido manteniendo favoritos e historial.
4. **Dado** una lista con actualización "al arrancar" o "diaria", **cuando** se cumple la
   condición, **entonces** se actualiza en segundo plano; si falla, se conserva la versión
   anterior y se indica el fallo sin interrumpir.
5. **Dado** la lista activa, **cuando** la elimino tras confirmar, **entonces** se activa otra
   lista disponible (la usada más recientemente) o, si no queda ninguna, la pantalla de
   bienvenida; si se estaba reproduciendo un canal de esa lista, la reproducción se detiene.
6. **Dado** dos listas, **cuando** marco favoritos en una, **entonces** no aparecen en la otra.

---

### User Story 7 - Ajustes básicos (Priority: P3)

El usuario elige el idioma de la interfaz (español o inglés), el canal de arranque (ninguno o
último visto) y oculta los grupos que no le interesan.

**Why this priority**: personalización deseable pero no necesaria para el valor principal.

**Independent Test**: cambiar cada ajuste, reiniciar la aplicación y verificar que se aplica.

**Acceptance Scenarios**:

1. **Dado** los ajustes, **cuando** cambio el idioma, **entonces** toda la interfaz cambia de
   inmediato y el ajuste se conserva al reiniciar.
2. **Dado** el canal de arranque "último visto", **cuando** abro la aplicación, **entonces**
   empieza a reproducirse el último canal sin acción adicional; con "ninguno", se muestra la
   lista.
3. **Dado** la gestión de grupos de una lista, **cuando** oculto un grupo, **entonces** deja de
   aparecer en la navegación, el zapping y la búsqueda, y puedo volver a mostrarlo desde ajustes.

---

### Edge Cases

- **Lista vacía**: se informa "La lista no contiene canales" y no se reemplaza una versión previa
  válida de esa lista.
- **Lista inaccesible** (sin red, error del servidor, tiempo agotado, archivo inexistente): mensaje
  con la causa; si había una versión en caché, se sigue usando y se indica su antigüedad.
- **Contenido que no es M3U** (HTML, binario, otro formato): se rechaza con "Formato no
  reconocido" sin alterar datos existentes.
- **Codificación incorrecta o mixta**: los nombres se muestran legibles; los caracteres
  irrecuperables se sustituyen sin descartar el canal.
- **Canales duplicados** (mismo nombre y URL en el mismo grupo): se muestran una sola vez; si solo
  coincide el nombre con distinta URL, se conservan ambos.
- **Grupos sin nombre** o canales sin grupo: se reúnen en un grupo "Sin grupo".
- **Canal sin logo o con logo roto/inaccesible**: monograma con hasta dos iniciales sobre un
  tono estable (FR-052); un logo fallido no se reintenta continuamente.
- **La URL de la lista cambia de contenido**: en cada actualización se reemplaza el contenido,
  preservando favoritos, historial y grupos ocultos según la identidad del canal.
- **Pérdida de red durante la reproducción**: hasta 3 reintentos (FR-020) con indicación "Reconectando…"
  y error claro al agotarse; la interfaz nunca se congela.
- **Stream que nunca arranca**: se abandona a los 10 segundos (FR-019) y se ofrece reintentar o pasar
  al siguiente.
- **Eliminación de la lista activa**: ver historia 6, escenario 5.
- **Sin conexión al arrancar**: la aplicación abre con los datos en caché; las actualizaciones
  automáticas se posponen sin mostrar errores intrusivos.
- **Lista enorme** (más de 50.000 entradas): se carga sin bloquear la interfaz; la navegación y
  la búsqueda siguen siendo fluidas.
- **Entrada de número de canal fuera de rango**: "Canal no encontrado" sin cambiar de canal.
- **Canal con protocolo no soportado** (RTMP, RTSP, UDP…): aparece en la lista y al
  reproducirlo muestra "Formato no soportado" sin intentar la conexión.
- **Grupo que se queda vacío por ocultar o actualizar**: no se muestra.

## Requirements *(mandatory)*

### Functional Requirements

**Gestión y carga de listas**

- **FR-001**: Los usuarios DEBEN poder añadir una lista indicando una URL (http/https) o un
  archivo local M3U/M3U8, y un nombre opcional (con nombre propuesto por defecto).
- **FR-002**: El sistema DEBE procesar listas M3U y M3U8 extendidas, reconociendo como mínimo el
  nombre del canal, su URL, grupo, logo, identificador y número de canal cuando la lista los
  proporcione, e ignorando sin error las directivas que no use.
- **FR-003**: El sistema DEBE cargar las entradas válidas de una lista aunque otras sean
  defectuosas, e informar del número de entradas ignoradas mediante un aviso no bloqueante.
- **FR-004**: El sistema DEBE detectar y comunicar con un mensaje comprensible: origen
  inaccesible, contenido que no es una lista M3U y lista sin canales.
- **FR-005**: El sistema DEBE mostrar el progreso de la carga y permitir cancelarla.
- **FR-006**: Los usuarios DEBEN poder renombrar una lista, editar su origen, actualizarla
  manualmente y eliminarla (con confirmación).
- **FR-007**: Los usuarios DEBEN poder configurar por lista la actualización automática: al
  arrancar, diaria o nunca (por defecto: nunca para archivos locales, al arrancar para URLs).
- **FR-008**: Las actualizaciones DEBEN ejecutarse en segundo plano sin interrumpir la
  reproducción ni la navegación; si fallan, se conserva la versión anterior.
- **FR-009**: Los usuarios DEBEN poder cambiar la lista activa desde un selector accesible en
  todas las vistas de navegación.
- **FR-010**: El sistema DEBE guardar localmente cada lista procesada para poder abrirla sin
  conexión y sin volver a descargarla.

**Navegación y reproducción**

- **FR-011**: El sistema DEBE presentar la navegación Grupos → Canales, con los grupos especiales
  "Favoritos" y "Vistos recientemente" al principio, seguidos de los grupos en el orden de la
  lista y "Sin grupo" al final.
- **FR-012**: Cada canal DEBE mostrar su nombre y su logo si existe; si no existe o falla, su
  monograma (FR-052).
- **FR-013**: El sistema DEBE guardar localmente los logos descargados y reutilizarlos sin volver
  a descargarlos mientras sigan referenciados por alguna lista.
- **FR-014**: Los usuarios DEBEN poder reproducir un canal con una sola activación.
- **FR-015**: Durante la reproducción a pantalla completa, los usuarios DEBEN poder ir al canal
  anterior/siguiente del grupo actual con flechas arriba/abajo, Canal+/Canal- y rueda del ratón,
  con paso circular en los extremos.
- **FR-016**: Los usuarios DEBEN poder introducir un número para saltar a un canal. El número de
  un canal es el que indique la lista; si no indica ninguno, su posición en la lista completa
  (empezando en 1).
- **FR-017**: El sistema DEBE mostrar un panel superpuesto breve con canal, grupo, número y
  estado (cargando, reproduciendo, reconectando, error) al empezar a reproducir, al cambiar de
  canal y a petición del usuario; se oculta solo tras 4 segundos sin interacción.
- **FR-018**: Volver desde la reproducción DEBE regresar a la lista con el foco en el canal que se
  estaba viendo y la posición de desplazamiento conservada.
- **FR-019**: Cuando un stream no muestra imagen en 10 segundos desde que se activa, o falla, el sistema DEBE
  mostrar un mensaje claro y ofrecer reintentar y pasar al siguiente canal.
- **FR-020**: Ante cortes de red o del stream durante la reproducción, el sistema DEBE
  reintentar hasta 3 veces, esperando 1, 2 y 4 segundos antes de cada intento, mostrando
  "Reconectando…"; si ninguno tiene éxito, muestra el error de FR-019. Cambiar de canal o volver
  cancela los reintentos pendientes de inmediato.
- **FR-021**: Ningún fallo de lista, logo o stream PUEDE bloquear la interfaz ni cerrar la
  aplicación.
- **FR-022a**: El sistema DEBE reproducir streams HTTP/HTTPS progresivos, HLS y MPEG-TS sobre
  HTTP/HTTPS. Los canales con otros protocolos (por ejemplo RTMP, RTSP, UDP/RTP) se cargan en la
  lista pero, al activarlos, muestran "Formato no soportado" y permiten pasar al siguiente.
- **FR-022b**: El sistema DEBE enviar el User-Agent y el Referer declarados para cada canal en la
  lista (directivas `#EXTVLCOPT` o atributos equivalentes de la entrada) al reproducir su stream.
  Los usuarios DEBEN poder definir en cada lista un User-Agent y un Referer por defecto, que se
  usan en la descarga de la lista, en los logos y en los canales que no declaren los suyos; los
  valores del canal tienen prioridad. Otras cabeceras y cookies se ignoran.
- **FR-022**: El sistema DEBE usar decodificación por hardware cuando el dispositivo la ofrezca
  para el contenido reproducido.

**Búsqueda**

- **FR-023**: Los usuarios DEBEN poder abrir la búsqueda con la tecla "/" y con un botón visible
  en las vistas de lista (accesible también con el mando).
- **FR-024**: Los resultados DEBEN actualizarse a medida que se escribe, sin bloquear la
  escritura.
- **FR-025**: La búsqueda DEBE ignorar mayúsculas/minúsculas y acentos/diacríticos, encontrar
  coincidencias parciales y tolerar erratas de hasta un carácter en consultas de 4 o más
  caracteres (dos en consultas de 8 o más), ordenando primero las coincidencias exactas, después
  las que empiezan por la consulta y por último las aproximadas.
- **FR-026**: Los usuarios DEBEN poder elegir el ámbito: toda la lista activa o el grupo actual.
- **FR-027**: La búsqueda DEBE excluir los grupos ocultos.

**Favoritos e historial**

- **FR-028**: Los usuarios DEBEN poder marcar y desmarcar favoritos desde la lista y durante la
  reproducción.
- **FR-029**: Los usuarios DEBEN poder reordenar los favoritos con ratón, teclado y mando; el
  orden persiste.
- **FR-030**: El sistema DEBE registrar el historial de reproducción por lista, el más reciente
  primero, sin duplicados, con un máximo de 50 canales.
- **FR-031**: Al abrir la aplicación con historial disponible, el sistema DEBE ofrecer retomar el
  último canal con una sola acción.
- **FR-032**: Los usuarios DEBEN poder borrar el historial de una lista.
- **FR-033**: Favoritos, historial y grupos ocultos DEBEN ser propios de cada lista.
- **FR-034**: Al actualizar una lista, favoritos, historial y grupos ocultos DEBEN conservarse
  identificando cada canal así: (1) por su identificador de la lista (tvg-id) si existe y es único
  en esa lista; (2) si no, por su nombre normalizado: sin distinguir mayúsculas, sin acentos, con
  espacios y signos de puntuación unificados y sin sufijos de calidad (como "HD", "FHD", "UHD",
  "4K", "SD", "1080p", "720p"). Si varios canales comparten el mismo nombre normalizado, se
  desempata por grupo y, si persiste, por orden de aparición. La URL no forma parte de la
  identidad.
- **FR-035**: Los favoritos que dejen de existir tras una actualización DEBEN mostrarse como "No
  disponible" y poder eliminarse; vuelven a estar disponibles si el canal reaparece.

**Ajustes**

- **FR-036**: Los usuarios DEBEN poder elegir el idioma de la interfaz entre español e inglés;
  por defecto, el idioma del sistema si es uno de ellos y, si no, inglés.
- **FR-037**: Los usuarios DEBEN poder elegir el canal de arranque: ninguno (por defecto) o último
  visto.
- **FR-038**: Los usuarios DEBEN poder ocultar y volver a mostrar grupos de cada lista; un grupo
  oculto no aparece en navegación, zapping ni búsqueda.

**Entrada, interfaz y accesibilidad**

- **FR-039**: Toda acción DEBE poder realizarse con ratón (o táctil en móvil), solo con teclado y
  con mando D-pad (arriba, abajo, izquierda, derecha, OK, Atrás y, si existen, Canal+/Canal-,
  teclas numéricas y Menú).
- **FR-040**: El elemento con foco DEBE ser siempre visible e inequívoco, y nunca PUEDE quedar
  el foco perdido o fuera de pantalla.
- **FR-041**: La interfaz DEBE adaptarse a tres disposiciones: TV (uso a distancia), escritorio
  (ventana redimensionable) y compacta (móvil táctil o ventana estrecha), según
  `docs/identidad-visual.md`, sección "Disposiciones". La legibilidad a distancia se mide con
  SC-013 y SC-014, y el uso táctil con filas de al menos 48 dp.
- **FR-042**: Las acciones secundarias de un canal (favorito, mover, información) DEBEN estar
  disponibles en un menú contextual accesible con clic derecho/pulsación larga, tecla de menú y
  botón Menú u OK mantenido del mando.

**Funcionamiento sin conexión, privacidad y rendimiento**

- **FR-043**: La aplicación DEBE funcionar sin conexión con las listas, logos, favoritos e
  historial ya guardados.
- **FR-044**: La aplicación NO PUEDE enviar datos a terceros ni establecer conexiones no
  iniciadas por una acción o configuración del usuario (cargar listas, logos, streams y
  actualizaciones configuradas).
- **FR-045**: Las URLs que contengan credenciales o tokens NUNCA PUEDEN mostrarse completas en
  pantalla ni escribirse en registros: se muestran enmascaradas (por ejemplo,
  `http://servidor.tv/…/****`). Al editar el origen, el valor completo solo se revela a petición
  explícita del usuario.
- **FR-046**: Las URLs de listas con credenciales DEBEN guardarse en el almacén seguro del
  sistema cuando exista. Si no existe o no está disponible, se guardan en un archivo local
  separado, accesible solo por el usuario propietario, y la aplicación muestra una única vez
  (al guardar la primera lista afectada) un aviso que explica que las credenciales no están
  protegidas por el sistema. Nunca se guardan junto al resto de datos de la lista.
- **FR-047**: Con listas de 50.000 canales, la navegación y la búsqueda DEBEN cumplir los
  criterios SC-003, SC-005 y SC-006.
- **FR-048**: La aplicación NO DEBE incluir, sugerir ni distribuir listas ni contenido.

**Identidad visual**

- **FR-049**: La interfaz DEBE aplicar la identidad visual Tolocha definida en
  `docs/identidad-visual.md`: superficies en verdes de pino oscuros, ocre como color de marca y de
  foco, musgo para estados correctos, tipografía del sistema y escalas diferenciadas para
  escritorio/móvil y TV.
- **FR-050**: El MVP DEBE ofrecer un único tema oscuro; también se usa en Android aunque el
  sistema esté en modo claro.
- **FR-051**: El elemento con foco DEBE distinguirse por relleno, anillo ocre y, en TV, un ligero
  aumento de tamaño, de modo que no dependa solo del color.
- **FR-052**: Los canales sin logo DEBEN mostrar un monograma con hasta dos iniciales de las
  palabras significativas de su nombre sobre uno de ocho tonos de la paleta, elegido siempre igual
  para el mismo nombre.
- **FR-053**: El emblema de TolochaIPTV (`assets/branding/emblem.svg`) DEBE usarse como icono de
  la aplicación en todas las plataformas (incluido el banner de Android TV) y en la pantalla de
  bienvenida.
- **FR-054**: La pantalla de bienvenida y los estados vacíos (lista sin canales, búsqueda sin
  resultados, favoritos vacíos) DEBEN mostrar la ilustración estática de sierra y pinar junto al
  mensaje correspondiente.

### Key Entities *(include if feature involves data)*

- **Lista**: fuente de canales del usuario. Atributos: nombre, origen (URL o archivo local),
  User-Agent y Referer por defecto (opcionales), política de actualización, fecha de última actualización correcta, estado de la última carga
  (correcta, fallida, número de entradas ignoradas). Contiene grupos y canales; tiene sus propios
  favoritos, historial y grupos ocultos.
- **Grupo**: agrupación de canales dentro de una lista, con nombre y posición. Especiales:
  "Favoritos", "Vistos recientemente" y "Sin grupo". Puede estar oculto.
- **Canal**: entrada reproducible de una lista. Atributos: nombre, URL del stream, grupo, logo
  (opcional), identificador de la lista (opcional), número de canal (de la lista o por posición),
  User-Agent y Referer propios (opcionales).
  Su identidad estable (FR-034) no depende de la URL.
- **Favorito**: referencia a la identidad estable de un canal dentro de una lista, con posición
  de orden y estado (disponible / no disponible).
- **Entrada de historial**: referencia a la identidad estable de un canal con el momento de la
  última reproducción.
- **Logo en caché**: imagen guardada localmente asociada a la dirección de la que procede.
- **Ajustes**: idioma, canal de arranque y lista activa; globales a la aplicación.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Un usuario nuevo, sin consultar ayuda, añade una lista y está viendo un canal en
  menos de 1 minuto (medido en pruebas con al menos 5 usuarios; objetivo: todos lo consiguen).
- **SC-002**: Con una lista de 50.000 canales ya guardada, la aplicación muestra la lista de
  canales en menos de 1 segundo desde que se abre, en el equipo de referencia (mini-PC x86 de
  gama media y TV box Android de 2 GB de RAM).
- **SC-003**: Una lista de 50.000 entradas se procesa en menos de 500 ms una vez obtenida.
- **SC-004**: El cambio de canal hasta ver la imagen tarda menos de 1,5 segundos en red estable.
- **SC-005**: Los resultados de búsqueda sobre 50.000 canales aparecen en menos de 100 ms tras
  cada pulsación.
- **SC-006**: El desplazamiento por listas y grupos de 50.000 canales se mantiene fluido (60
  imágenes por segundo sin saltos perceptibles) en el equipo de referencia.
- **SC-007**: La memoria propia de la aplicación (sin driver gráfico ni bibliotecas compartidas)
  es menor de 180 MB con una lista cargada sin reproducir y de 250 MB reproduciendo en 1080p.
- **SC-008**: El 100 % de las acciones del MVP se verifican con las tres formas de entrada
  (ratón, solo teclado y mando D-pad).
- **SC-009**: Cero cierres inesperados o bloqueos al cargar la batería completa de listas de
  prueba "sucias" y al ejecutar los casos límite de esta especificación.
- **SC-010**: El 100 % de los favoritos de una lista se conservan tras una actualización en la
  que cambian las URLs, los grupos o los sufijos de calidad, pero no los identificadores ni el
  nombre base de los canales.
- **SC-011**: Ninguna URL con credenciales aparece completa en pantalla ni en los registros de la
  aplicación en ninguna de las pruebas.
- **SC-012**: En un sistema sin almacén seguro, el archivo de credenciales no es legible por
  otros usuarios del equipo y el aviso de riesgo se muestra exactamente una vez.
- **SC-013**: El 100 % de los textos de la interfaz alcanzan un contraste mínimo de 4,5:1 sobre su
  fondo, incluido el panel superpuesto sobre el vídeo.
- **SC-014**: En las pruebas con usuarios, todos identifican qué elemento tiene el foco a 3 metros
  de una TV de 40" o más en menos de 2 segundos.

## Assumptions

- El usuario ya dispone de sus listas M3U/M3U8 y de los derechos para verlas; la aplicación no
  proporciona contenido.
- Las listas se obtienen por http/https o desde archivo local; no se requieren otros protocolos
  de obtención de listas en el MVP. Los streams admitidos se definen en FR-022a.
- La identidad estable de un canal sigue FR-034; si un proveedor cambia los nombres de forma
  sustancial y no usa identificadores, los favoritos afectados se mostrarán como "No disponible".
- La detección de duplicados considera duplicado solo el mismo nombre y la misma URL en el mismo
  grupo.
- El número de canal sigue la numeración de la lista cuando existe; si no, la posición en la
  lista completa. Los grupos ocultos no alteran la numeración.
- El historial guarda hasta 50 canales por lista.
- En móvil, la entrada táctil cumple el papel del ratón; en Android TV, el mando D-pad es la
  entrada principal.
- La entrada de búsqueda en TV usa el teclado en pantalla del sistema.
- Los tiempos de arranque y reconexión de streams se fijan en FR-019 y FR-020; el tiempo máximo
  de descarga de listas y logos se fija en la planificación.
- Plataformas: Linux (X11 y Wayland) y Android 8.0+ (móvil y Android TV) como primarias; Windows
  como secundaria, con el mismo comportamiento funcional.
- El aspecto visual sigue `docs/identidad-visual.md`; un tema claro queda fuera del MVP.
- Fuera de alcance del MVP: guía de programación (EPG), login Xtream Codes, catch-up/timeshift,
  grabación, cambio automático de frecuencia de refresco, selección de pistas de audio y
  subtítulos, picture-in-picture, sincronización entre dispositivos, control parental y
  Chromecast.
