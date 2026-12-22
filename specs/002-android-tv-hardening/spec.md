# Feature Specification: Endurecimiento y validación en Android TV

**Feature Branch**: `002-android-tv-hardening` (sin rama propia: se trabaja en `dev`)

**Created**: 2026-12-21

**Status**: Cerrada (2026-12-22), con las medidas pendientes que recoge `tasks.md` («Cierre»)

**Input**: User description: "Endurecimiento y validación en Android TV de TolochaIPTV (continuación
del MVP 001, versión 0.1.0 ya publicada como pre-release). Objetivo: que la app Android sea
fiable en una caja Android TV real y que lo ya publicado esté validado: medidas en la caja de 2 GB
con mando, sincronización del vídeo con la pantalla, almacén de claves seguro en Android, listas
por HTTPS, versión de lanzamiento firmada y validación de la guía
rápida del MVP en Linux X11, Linux Wayland, Windows y la caja Android TV."

Esta especificación recoge lo que el MVP (001) dejó trasladado: T012, T013 y T120, la parte de T014
sobre HTTPS y almacén de claves, y la parte de T117 sobre el paquete firmado. Los
fallos o necesidades que aparezcan al probar la 0.1.0 se añadirán aquí o en especificaciones
nuevas.

## Clarifications

### Session 2026-12-21

- Q: ¿La caja de referencia es de 64 o de 32 bits, y se soporta ARM de 32 bits? → A: Android se
  soporta solo en 64 bits (ARM de 64 bits y x86_64); ARM de 32 bits queda descartado, no aplazado.
- Q: ¿Dónde se publica la aplicación de Android? → A: Solo como APK firmado en las releases de
  GitHub; el AAB y Google Play quedan fuera de esta especificación.
- Q: ¿Qué hace la aplicación ante un certificado HTTPS que el sistema no reconoce? → A: Lo rechaza
  siempre y explica el motivo; no hay excepciones por lista ni ajuste global.
- Q: Si la caja no alcanza un objetivo de rendimiento o memoria, ¿se detiene la versión? → A: Solo
  bloquean los límites de memoria de la constitución; el resto de objetivos se registra con la
  medida real y se abre una incidencia.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Ver la televisión en una caja Android TV real (Priority: P1)

Una persona instala la aplicación en una caja Android TV de 2 GB, añade su lista y ve canales con
el mando a distancia. La imagen es fluida, el cambio de canal es rápido y la aplicación no se
queda sin memoria. Quien mantiene el proyecto deja registradas las medidas de esa caja para
saber si el MVP cumple lo prometido en un equipo modesto.

**Why this priority**: Android TV es el destino principal del producto y todavía no se ha probado
en un equipo real. Sin estas medidas, los objetivos de rendimiento y memoria del MVP son solo una
suposición.

**Independent Test**: Con la caja de referencia y una lista de pruebas, reproducir la batería de
canales (H.264 y HEVC, 720p y 1080p, HLS y MPEG-TS), medir y anotar los resultados. Se puede
hacer sin ninguna de las demás historias.

**Acceptance Scenarios**:

1. **Given** la caja de referencia con la aplicación instalada y una lista de 50.000 canales,
   **When** se abre la aplicación con el mando, **Then** la lista de grupos aparece en menos de
   1 s y se puede recorrer con el cruceta a 60 fotogramas por segundo.
2. **Given** un canal de 1080p reproduciéndose, **When** se pulsa Canal+ o Canal− diez veces
   seguidas, **Then** cada cambio muestra imagen en menos de 1,5 s con la red estable y la
   memoria propia de la aplicación no supera el presupuesto de reproducción.
3. **Given** un canal de 1080p reproduciéndose durante 30 minutos, **When** se compara con el
   inicio, **Then** no hay saltos de imagen perceptibles ni crecimiento de memoria continuado.
4. **Given** un canal cuyo formato la caja no puede decodificar por hardware, **When** se
   reproduce, **Then** la aplicación lo reproduce igualmente o muestra un mensaje claro, sin
   cerrarse ni dejar la pantalla en negro sin explicación.

---

### User Story 2 - Credenciales guardadas de forma segura en Android (Priority: P1)

Una persona añade una lista cuya dirección lleva usuario y contraseña o un token. La aplicación
guarda esos datos protegidos por el sistema, de modo que no quedan legibles dentro de los
archivos de la aplicación ni aparecen en los registros. Quien ya tenía listas con credenciales de
la versión anterior no tiene que volver a introducirlas.

**Why this priority**: Es un principio de la constitución (secretos en el almacén seguro del
sistema cuando exista) y hoy en Android las credenciales van a un archivo privado sin cifrar
con la clave del sistema.

**Independent Test**: Guardar una lista con credenciales, inspeccionar el almacenamiento privado
y los registros de la aplicación y comprobar que no hay ni rastro del secreto en claro; actualizar
desde la versión 0.1.0 y comprobar que la lista sigue cargando.

**Acceptance Scenarios**:

1. **Given** una lista con credenciales añadida en Android, **When** se examina el almacenamiento
   privado de la aplicación y los registros, **Then** ninguna credencial ni dirección con token
   aparece en claro.
2. **Given** listas con credenciales creadas con la versión 0.1.0, **When** se actualiza a la
   versión nueva y se abre la aplicación, **Then** esas listas se siguen actualizando sin pedir
   nada al usuario y sus credenciales pasan al almacén seguro.
3. **Given** que el almacén seguro no está disponible o falla, **When** se intenta guardar una
   credencial, **Then** la aplicación lo dice con un mensaje claro y no la guarda en claro sin
   avisar.

---

### User Story 3 - Listas por HTTPS en Android (Priority: P1)

Una persona añade una lista que se descarga por HTTPS y funciona igual que en escritorio. Si el
certificado del servidor no es válido, la aplicación explica el problema en lugar de fallar
sin más.

**Why this priority**: Casi todos los proveedores usan HTTPS y solo se ha comprobado la descarga
sin cifrar en Android.

**Independent Test**: Añadir en Android una lista alojada en un servidor HTTPS con certificado de
una autoridad pública, otra con certificado caducado o autofirmado y otra que redirige de HTTP a
HTTPS.

**Acceptance Scenarios**:

1. **Given** una lista en un servidor HTTPS con certificado válido, **When** se añade en Android,
   **Then** se descarga y sus canales aparecen.
2. **Given** un servidor con certificado caducado, autofirmado o de nombre incorrecto, **When** se
   añade la lista, **Then** se muestra un mensaje que explica el problema del certificado y lo
   distingue de un fallo de red, no se descarga nada y no se ofrece continuar de todos modos.
3. **Given** una lista que redirige de HTTP a HTTPS, **When** se añade, **Then** se sigue la
   redirección y se descarga igual.

---

### User Story 4 - Versión de lanzamiento firmada para Android (Priority: P2)

Quien mantiene el proyecto publica un paquete de Android firmado con su clave, instalable en
cualquier dispositivo de 64 bits y actualizable sobre sí mismo en versiones futuras. La clave nunca
está en el repositorio ni aparece en los registros de la integración continua.

**Why this priority**: El APK de depuración de la 0.1.0 es válido para probar pero no para
distribuir: está firmado con una clave de depuración y las actualizaciones futuras no podrían
instalarse encima.

**Independent Test**: Generar el paquete de lanzamiento desde la integración continua con la
clave aportada como secreto, instalarlo en un dispositivo limpio y comprobar que otro paquete
firmado con la misma clave se instala encima conservando los datos.

**Acceptance Scenarios**:

1. **Given** la clave de firma configurada como secreto del repositorio, **When** se publica una
   versión, **Then** se adjunta un paquete instalable firmado con ella.
2. **Given** una versión de lanzamiento ya instalada, **When** se instala otra versión posterior
   firmada con la misma clave, **Then** se actualiza conservando las listas y los ajustes.
3. **Given** una ejecución sin acceso a la clave (por ejemplo, una contribución de un tercero),
   **When** se construye, **Then** se genera un paquete de depuración y la ejecución no falla ni
   revela nada de la clave.
4. **Given** un dispositivo de 32 bits, **When** se intenta instalar el paquete, **Then** la
   documentación de instalación ya ha advertido de que Android requiere 64 bits.

---

### User Story 5 - Validar el MVP en todas las plataformas (Priority: P2)

Quien mantiene el proyecto recorre la guía rápida del MVP en Linux con X11, Linux con Wayland,
Windows y la caja Android TV, y anota el resultado de cada sección. La tabla que compara qué
acciones se pueden hacer con ratón, teclado y mando queda completa y verificada.

**Why this priority**: Es la validación que faltaba para dar el MVP por comprobado. Linux está
probado a mano (no Wayland de forma explícita); Windows solo se sabe que se instala y arranca.

**Independent Test**: Seguir la guía rápida en un entorno y rellenar su fila de resultados; es
independiente por plataforma.

**Acceptance Scenarios**:

1. **Given** una instalación limpia en cada plataforma, **When** se sigue la guía rápida
   (secciones 1 a 5), **Then** cada sección queda anotada como superada o con el fallo
   encontrado.
2. **Given** Windows, **When** se instala el paquete y se reproduce un canal, **Then** hay
   imagen y sonido, y los resultados quedan registrados.
3. **Given** la tabla de paridad de entrada, **When** se verifica cada acción con ratón, teclado y
   mando, **Then** todas las celdas están comprobadas y las que fallan generan una incidencia.

---

### User Story 6 - Decidir la sincronización del vídeo con la pantalla (Priority: P3)

Quien mantiene el proyecto comprueba si adaptar la reproducción a la frecuencia real de la
pantalla (50 o 60 Hz) elimina los pequeños saltos en emisiones con fotogramas a 25, 50 o 60
por segundo, y decide si se adopta.

**Why this priority**: Mejora la suavidad, pero el MVP ya reproduce bien sin ello; es una
decisión informada, no un fallo.

**Independent Test**: Reproducir durante 30 minutos emisiones de 25, 50 y 60 fotogramas por
segundo en pantallas a 50 y 60 Hz, con y sin la adaptación, y comparar los saltos.

**Acceptance Scenarios**:

1. **Given** una pantalla a 50 Hz y otra a 60 Hz, **When** se reproduce cada tipo de emisión
   30 minutos con y sin adaptación, **Then** se anota la cantidad de saltos y la desviación en
   cada combinación.
2. **Given** los resultados, **When** se decide, **Then** queda registrado si se adopta, en qué
   condiciones y por qué.

---

### Edge Cases

- La caja decodifica por hardware solo algunos formatos: HEVC o formatos de 10 bits pueden fallar
  donde H.264 funciona; la aplicación debe reproducir por otra vía o explicarlo.
- La caja tiene muy poca memoria libre porque el sistema u otras aplicaciones ocupan buena parte
  de los 2 GB.
- Una lista con credenciales ya guardada con la versión 0.1.0 al actualizar; y el caso de que la
  migración se interrumpa a medias (no se pierden credenciales ni se quedan duplicadas en claro).
- El usuario borra los datos de la aplicación o desinstala: las credenciales del almacén seguro no
  deben sobrevivir como residuos accesibles.
- Un servidor con certificado autofirmado o emitido por una autoridad privada (por ejemplo, de una
  red doméstica): no se acepta nunca; el mensaje debe explicar el motivo y que la aplicación no
  ofrece excepciones.
- Servidores que solo admiten versiones antiguas de HTTPS.
- Un dispositivo Android de 32 bits (algunas cajas lo son aunque su procesador sea de 64 bits): no
  puede instalar el paquete; la documentación lo advierte antes de instalar.
- Un paquete firmado con una clave distinta de la de una instalación previa no puede instalarse
  encima; debe documentarse cómo pasar de depuración a lanzamiento (desinstalar y volver a
  instalar).
- Pantallas que cambian de 50 a 60 Hz al arrancar o al cambiar de contenido.
- Contribuciones externas a la integración continua: sin acceso a secretos.

## Requirements *(mandatory)*

### Functional Requirements

**Validación en la caja de referencia**

- **FR-001**: Quien mantiene el proyecto MUST poder reproducir en la caja de referencia una
  batería de canales de prueba definida (H.264 y HEVC, 720p y 1080p, HLS y MPEG-TS) y registrar
  para cada uno si se decodifica por hardware, si se reproduce y los tiempos de primer
  fotograma.
- **FR-002**: Se MUST medir en la caja la memoria propia de la aplicación en reposo y
  reproduciendo 1080p, con el mismo criterio que en el MVP (sin drivers gráficos ni bibliotecas
  compartidas).
- **FR-003**: Se MUST medir en la caja la fluidez de la interfaz al recorrer una lista de 50.000
  canales con el mando, el tiempo de arranque hasta ver la lista y el tiempo de cambio de canal.
- **FR-004**: Si un formato no puede decodificarse por hardware, la aplicación MUST seguir
  reproduciéndolo por otra vía o mostrar un mensaje comprensible; nunca cerrarse ni mostrar solo
  pantalla negra.
- **FR-005**: Los resultados de cada medida MUST quedar registrados con el modelo de la caja, la
  versión de Android y la versión de la aplicación.
- **FR-005b**: Cuando una medida no alcance su objetivo, MUST registrarse el valor real y abrirse
  una incidencia. Solo incumplir los límites de memoria de la constitución impide dar por terminada
  esta especificación y publicar una versión que declare Android TV validado.

**Credenciales y redes en Android**

- **FR-006**: En Android, las credenciales y las direcciones con token MUST guardarse con el
  almacén seguro del sistema y MUST NOT quedar en claro en el almacenamiento de la aplicación ni
  en los registros.
- **FR-007**: Al actualizar desde la versión 0.1.0, las credenciales ya guardadas MUST pasar al
  almacén seguro automáticamente, sin intervención del usuario y sin dejar copia en claro al
  terminar.
- **FR-008**: Si el almacén seguro falla o no está disponible, la aplicación MUST informar al
  usuario y MUST NOT guardar credenciales en claro sin avisar.
- **FR-009**: En Android, la descarga de listas por HTTPS MUST funcionar con certificados válidos
  de autoridades públicas y seguir redirecciones de HTTP a HTTPS.
- **FR-010**: Ante un certificado inválido, autofirmado o de una autoridad no reconocida por el
  sistema, la aplicación MUST mostrar un mensaje que explique el motivo y lo distinga de un fallo
  de red, MUST NOT descargar la lista y MUST NOT ofrecer excepciones por lista ni ajuste global.

**Distribución**

- **FR-011**: Cada versión MUST poder publicar un paquete de Android de lanzamiento firmado con
  la clave del proyecto, que se actualiza sobre versiones anteriores firmadas con la misma clave
  conservando los datos.
- **FR-012**: La clave de firma y sus contraseñas MUST NOT estar en el repositorio ni aparecer en
  los registros de la integración continua; sin acceso a ellas, la construcción MUST generar un
  paquete de depuración y terminar con éxito.
- **FR-013**: La documentación de instalación MUST indicar que Android se soporta solo en
  dispositivos de 64 bits (ARM de 64 bits y x86_64) y cómo comprobar la arquitectura de la caja.

**Validación multiplataforma**

- **FR-014**: La guía rápida del MVP (secciones 1 a 5) MUST ejecutarse en Linux X11, Linux
  Wayland, Windows y la caja Android TV, anotando el resultado de cada sección.
- **FR-015**: La tabla de paridad de entrada MUST completarse comprobando cada acción con ratón,
  teclado y mando; cada fallo MUST registrarse como incidencia.
- **FR-016**: En Windows se MUST comprobar que, tras instalar el paquete, se añade una lista y se
  reproduce un canal con imagen y sonido.

**Sincronización con la pantalla**

- **FR-017**: Se MUST medir, durante 30 minutos por combinación, la regularidad de la
  reproducción con y sin adaptación a la frecuencia de la pantalla en pantallas de 50 y 60 Hz, y
  registrar la decisión (adoptar o no) con sus condiciones.

**Heredados de la constitución**

- **FR-018**: Ninguna medida ni validación MUST introducir telemetría, analítica ni conexiones no
  iniciadas por el usuario; las medidas se anotan a mano o con herramientas locales.
- **FR-019**: Los resultados publicados MUST NOT incluir direcciones de listas ni credenciales
  reales, y la aplicación MUST NOT incluir, sugerir ni distribuir contenido.

### Key Entities

- **Dispositivo de referencia**: equipo en el que se mide (modelo, versión de Android o del
  sistema, memoria, arquitectura, pantalla y frecuencia).
- **Informe de validación**: conjunto de resultados de un dispositivo para una versión: medidas,
  secciones de la guía superadas o falladas, e incidencias asociadas.
- **Batería de canales de prueba**: lista fija de emisiones locales o públicas de prueba, con
  formato, resolución y tipo, usada para comparar dispositivos y versiones.
- **Credencial protegida**: usuario, contraseña o token de una lista, guardado por el sistema y
  referenciado desde la lista sin copiarse en claro.
- **Paquete de lanzamiento**: instalable firmado con la clave del proyecto; su identidad de firma
  permite actualizarlo.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: En la caja de referencia, el 100 % de los canales H.264 de 1080p de la batería se
  reproduce 30 minutos sin saltos perceptibles, y los que la caja no decodifica por hardware
  quedan listados con su comportamiento (reproducen por otra vía o muestran un mensaje).
- **SC-002**: En la caja, la memoria propia de la aplicación se mantiene por debajo de 180 MB en
  reposo y de 250 MB reproduciendo 1080p, como exige la constitución. Este es el único criterio
  de rendimiento que bloquea la publicación de una versión que declare Android TV validado.
- **SC-003**: En la caja, el cambio de canal muestra imagen en menos de 1,5 s en el 95 % de los
  cambios con la red estable, y la lista de grupos de 50.000 canales aparece en menos de 1 s; si
  no, se registra la medida real y se abre una incidencia (no bloquea).
- **SC-004**: En la caja, el desplazamiento con el mando por una lista de 50.000 canales se
  mantiene a 60 fotogramas por segundo; si no, se registra la medida real y se abre una
  incidencia (no bloquea).
- **SC-005**: Tras guardar una lista con credenciales en Android, el 0 % de las credenciales
  aparece en claro en el almacenamiento de la aplicación y en los registros.
- **SC-006**: El 100 % de las listas con credenciales creadas con la versión 0.1.0 siguen
  funcionando tras la actualización, sin que el usuario haga nada.
- **SC-007**: Una lista HTTPS con certificado válido se añade en Android en el mismo tiempo que
  en escritorio (±20 %), y el 100 % de los certificados inválidos de la batería muestran un
  mensaje distinto de un fallo de red.
- **SC-008**: Un paquete de lanzamiento firmado se instala en un dispositivo limpio y se
  actualiza sobre sí mismo conservando datos, y el 0 % de los registros de la integración
  continua contiene material de la clave.
- **SC-009**: La documentación de instalación indica el requisito de 64 bits y cómo comprobarlo,
  y el 0 % de los paquetes publicados promete soporte para 32 bits.
- **SC-010**: Las secciones 1 a 5 de la guía rápida tienen resultado anotado en las cuatro
  plataformas (Linux X11, Linux Wayland, Windows y caja Android TV) y la tabla de paridad de
  entrada tiene el 100 % de las celdas comprobadas.
- **SC-011**: Existe una decisión documentada sobre la sincronización con la pantalla, respaldada
  por mediciones de 30 minutos en 50 y 60 Hz.

## Assumptions

- El usuario aporta la caja Android TV de 2 GB (modelo y arquitectura por determinar al probar), la
  pantalla donde medir 50 y 60 Hz y un equipo con Windows y otro con Wayland para las pruebas.
- El usuario aporta la clave de firma como secreto de GitHub cuando se llegue a la historia 4; la
  generación de la clave es suya y no se guarda en el repositorio.
- La batería de canales de prueba usa emisiones locales o públicas de prueba y nunca listas
  reales de proveedores; el usuario puede añadir las suyas para comprobaciones privadas sin
  publicarlas.
- Los objetivos numéricos (cambio de canal, fluidez, memoria) son los del MVP (SC-002, SC-004,
  SC-006 y SC-007 de la especificación 001) y la constitución; no se redefinen aquí.
- Los fallos que se encuentren en la validación se corrigen en esta especificación si bloquean un
  criterio de éxito, o se abren como especificaciones nuevas si son funcionalidad nueva.
- Los dispositivos de 32 bits están fuera de alcance por decisión del usuario (2026-12-21); la
  caja de referencia es de 64 bits.
- El sistema de entrega es el actual (GitHub Releases) y se mantiene el flujo `dev` → `main`.
- Solo se publica el APK firmado en GitHub; el paquete AAB, la ficha y la revisión de Google Play
  están fuera de alcance y, si se decide, serían una especificación propia.
