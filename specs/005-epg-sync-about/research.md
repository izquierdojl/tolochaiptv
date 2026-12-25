# Research: Guía, datos compartidos, copia de seguridad y «Acerca de»

Continúa la numeración de 004. **Medido** significa comprobado el 2026-12-23 con un prototipo desechable en un
Ryzen 5 5500U; las cifras de la caja Android TV están por medir y se indican como estimación. **Consultado**
significa leído ese día en la documentación oficial.

## Bloque C: «Acerca de» y actualización

### R-53. Consultar la última versión

- **Decision**: `GET https://api.github.com/repos/izquierdojl/tolochaiptv/releases/latest` con el `Fetcher` actual y
  `serde_json`. Se usan `tag_name`, `published_at`, `html_url`, `body` y, de `assets`, el que acaba en `.apk`
  (`size`, `digest`, `browser_download_url`).
- **Medido**: responde con la v0.4.0, `draft` y `prerelease` en falso, y tamaño y huella SHA-256 de los seis paquetes.
  El límite sin cuenta es de 60 consultas por hora y dirección IP, de sobra para una al día.
- **Comparar versiones**: tres números, con la biblioteca estándar. Una versión local mayor cuenta como al día.
- **Privacidad**: la petición lleva solo el `User-Agent` de siempre (`TolochaIPTV/x.y.z`), sin identificador.
- **Novedades**: `body` es Markdown. Se muestra como texto, quitando las marcas y lo que sigue a la línea `---`, que son
  notas de licencias. No se incorpora un intérprete de Markdown.
- **Alternatives considered**: leer la página HTML (frágil); un archivo propio de versiones (otra cosa que publicar).

### R-54. Instalar el APK en Android

- **Decision**: descargar a la caché privada y entregarlo a `PackageInstaller` desde `TolochaActivity`:
  1. `canRequestPackageInstalls()`; si no, explicación y `ACTION_MANAGE_UNKNOWN_APP_SOURCES`. Si el televisor no
     tiene esa pantalla, se abre la de seguridad y, si tampoco existe, queda la explicación;
  2. comprobar tamaño, SHA-256 (con `MessageDigest`, incluido en Android) y que el paquete, la firma y un
     `versionCode` mayor coincidan con lo esperado (`getPackageArchiveInfo`);
  3. escribir la sesión, borrar el archivo y confirmar. Con `STATUS_PENDING_USER_ACTION` se abre el `Intent` de
     `EXTRA_INTENT`, que es el instalador del sistema.
- **Consultado**: `STATUS_FAILURE_CONFLICT` cubre los certificados incompatibles y `STATUS_FAILURE_INVALID`, el APK
  dañado o mal firmado. Se traducen a mensajes propios.
- **Espacio**: el APK ocupa 142 MB y durante la copia a la sesión existe dos veces. Se exige libre el doble de su
  tamaño antes de empezar.
- **Permiso nuevo**: `REQUEST_INSTALL_PACKAGES`.
- **Descarga**: `Timeouts` propio, sin límite total (el de las listas es de 120 s) y 20 s por lectura. No se
  reanuda: un corte empieza de nuevo.
- **Alternatives considered**: `ACTION_VIEW` con un `ContentProvider` (más piezas y sin códigos de error); escribir
  directamente en la sesión (ahorra espacio, pero no permite comprobar la firma antes de abrir el instalador).

### R-55. Verificación de desarrolladores de Google (riesgo externo)

- **Consultado**: desde el 30-09-2026 rige en Brasil, Indonesia, Singapur y Tailandia para las tiendas participantes;
  las instalaciones directas aún no están afectadas. En 2027 se extiende a todo el mundo. Entonces, una aplicación
  no registrada solo se podrá instalar **o actualizar** con el «flujo avanzado» del usuario o por ADB. Las páginas
  hablan de móviles y tabletas y no aclaran Android TV.
- **Decision**: el diseño no cambia. Si el sistema rechaza la instalación, se muestra el motivo y el enlace a la página de
  la versión.
- **Pendiente, fuera del código y a cargo del usuario**: registrar el paquete y la huella de la clave antes de 2027. La
  cuenta de distribución limitada es gratuita, pero cubre 50 dispositivos autorizados uno a uno; la completa cuesta
  25 dólares.
- **Fuentes**: [anuncio](https://android-developers.googleblog.com/2026/03/android-developer-verification.html),
  [guía](https://developer.android.com/developer-verification).

### R-56. Abrir enlaces

- **Decision**: `webbrowser` 1.2 en Linux y Windows (ya lo compila Slint; solo se declara) e `Intent.ACTION_VIEW` en
  Android. La dirección está siempre visible por si no hay navegador.
- **Por validar**: AppImage y Flatpak, donde el navegador se abre desde un entorno distinto.

## Bloque A: guía

### R-57. Leer XMLTV

- **Decision**: `quick-xml` 0.43 con `encoding` (`DecodingReader`), como lector por eventos, y `flate2` para gzip. Se
  detecta gzip por sus primeros bytes, no por la extensión.
- **Medido**, con 5.000 canales, 7 días y 1.050.000 programas (18 MB comprimidos, 381 MB de XML):

| Operación | Tiempo | Memoria máxima del proceso |
|---|---|---|
| Descomprimir y leer | 1,2 s | 5,5 MB |
| Además, guardar en SQLite | 2,5 s | 9,5 MB |

  Una caja entre 5 y 10 veces más lenta tardaría de 13 a 25 s; SC-003 pide menos de 60.
- **Dependencias nuevas** (principio VIII): `quick-xml` (MIT, mantenido; la biblioteca estándar no lee XML; escribir uno
  tolerante es más código y riesgo). `flate2` ya se compila en todas las plataformas.
- **Límites**: 2 GB descomprimidos, 1.000 caracteres por descripción y 1.500.000 programas **guardados**, contados tras quedarse
  con los canales de la lista y el periodo de FR-008. Tres semanas de 5.000 canales (unos 3 millones, 1,1 GB) se aceptan.
  Las entidades externas no se resuelven.
- **Alternatives considered**: `roxmltree` (carga el documento entero); XZ y ZIP (poco usados; se rechazan con un mensaje).

### R-58. Dónde se guarda la guía

- **Decision**: un archivo SQLite por lista, `guides/<id>.sqlite`, aparte de la base principal. Se construye con otro nombre
  y sustituye al anterior al terminar. Lo abre un hilo propio (`GuideWorker`), que cierra el antiguo antes del cambio, porque
  Windows no permite reemplazar un archivo abierto.
- **Rationale**: cargar un millón de filas en la base principal bloquearía favoritos y progreso, que comparten hilo. Un archivo
  aparte da sustitución atómica (FR-006) y se borra con la lista.
- **Medido**: 242 MB con todos los canales. En la práctica es mucho menos, porque solo se guardan los de la lista (FR-008).
- **Consulta medida**: programa actual de 5.000 canales, 42 ms; 24 horas de 500 canales, 7 ms (SC-004 pide < 500).

### R-59. Asociar canales

- **Decision**: durante la carga, primero por `tvg_id` exacto; después sin distinguir mayúsculas; después por el nombre
  normalizado de `identity`, solo si corresponde a un único canal de la guía. Se guarda la tabla de asociaciones con el
  identificador y el nombre, no con el índice, que cambia al actualizar la lista.
- **Límite conocido**: un canal añadido a la lista después de cargar la guía no tiene programas hasta la siguiente renovación.

### R-60. De dónde sale la dirección

- **Decision**: el parser M3U lee `x-tvg-url` y `url-tvg` de la cabecera `#EXTM3U`; si hay varias separadas por comas, la
  primera. Se guarda en la tabla `playlists`, **no** en la instantánea: así no cambia su formato y las copias sin conexión
  siguen valiendo tras actualizar la aplicación.
- **Consecuencia**: en las listas ya guardadas la dirección aparece al volver a cargarlas. Las de archivo se releen una vez al
  estrenar la versión; las de dirección con política «nunca» esperan a «Actualizar ahora», y la pantalla de la lista lo dice.
- **Activación** (principio VII): `guide_mode` vale `ask` en las listas existentes. Al detectar una guía se ofrece activarla una vez;
  hasta entonces no se conecta. En las nuevas, el formulario muestra la opción marcada y guardar es la acción que la configura.
- **Credenciales**: las guías de Xtream llevan usuario y contraseña. `has_credentials` ya los detecta; se añaden dos
  entradas al almacén seguro (R-66).

### R-61. Cuándo se renueva

- **Decision**: `GuideScheduler`, junto a `RefreshScheduler`: solo la lista activa, 24 h después del último éxito. Tras un
  fallo reintenta a la hora, con un máximo de tres intentos seguidos; el contador vuelve a cero con un éxito o 24 h después del
  último intento. Momento y número se guardan, para que reiniciar la aplicación no los altere. Se consulta al arrancar, al cambiar de lista y cada
  15 minutos, después de mostrar los canales.

### R-62. «Ahora» sin cargar la interfaz

- **Decision**: un mapa en memoria con el programa actual y el siguiente de cada canal **de la guía**, y un vector de canal a
  guía. Las filas lo consultan al dibujarse, como el progreso. El hilo de la guía lo rehace cada vez que termina algún
  programa, agrupando en ventanas de 15 s (FR-011 pide 30).
- **Memoria estimada**: 5.000 canales × 200 bytes = 1 MB.
- **Retroceso en directo**: el panel usa la hora actual menos la distancia al directo de `Timeshift`.
- **Parrilla**: el controlador pide solo las filas y horas visibles más un margen, y entrega a Slint celdas ya colocadas. No
  se crean elementos para lo que no se ve.

### R-63. Hora local

- **Decision**: los programas se guardan en UTC. `chrono` 0.4 con `clock` convierte a la hora local; ya lo compila Slint en las tres
  plataformas. Las fechas de XMLTV (`AAAAMMDDhhmmss +hhmm`) se leen a mano; sin zona, se toman como UTC.
- **Alternatives considered**: `jiff` (duplicaría lo que ya hay); la biblioteca estándar (no conoce zonas horarias).

## Bloques B y D: datos compartidos y copia de seguridad

### R-64. Modelo de combinación

- **Decision**: cada elemento (configuración de una lista, favorito, orden de favoritos, grupo oculto, entrada de historial,
  progreso, pista, miembro) lleva una marca de **reloj lógico híbrido**: milisegundos, contador y dispositivo. Gana la mayor.
- **Rationale**: al recibir un cambio, el reloj propio avanza hasta superarlo, así que un cambio posterior nunca pierde aunque
  la hora del sistema esté atrasada (caso límite de la especificación).
- **Borrados**: quedan como marca permanente. El de una lista es definitivo para su `uid`: si se recupera, lo hace con otro.
- **Al unirse no cuentan los borrados previos** de ninguno de los dos (FR-031): lo vivo en uno de los lados sigue vivo. Sin esta
  regla, unirse o volver a un grupo podría borrar datos en todos. Es una combinación distinta de la normal y se hace una sola vez, en
  el que se une, antes del primer intercambio.
- **Historial**: «Borrar historial» es una única marca por lista, que descarta todo lo anterior.
- **Límites de 50 y 2.000**: descartar por límite **no** es un borrado y no se propaga. Cada lista guarda un «horizonte», la
  marca más alta descartada; lo que llegue por debajo y no se conozca se ignora, para que no reaparezca.
- **Orden de favoritos**: un elemento con la secuencia de claves; los que falten van al final (`Favorites::reorder` ya lo hace).
- **Se marca siempre**, también sin compartir: así, al unir o importar, se sabe qué es más reciente.
- **Alternatives considered**: copiar la base de datos entera (perdería cambios concurrentes); una biblioteca CRDT como
  `automerge` (grande, y aquí basta con el último cambio por elemento).

### R-65. Intercambio

- **Decision**: cada dispositivo numera sus filas con un contador local que crece con todo cambio, propio o recibido. Para cada
  compañero recuerda hasta dónde ha confirmado y le envía lo posterior. Aplicar algo ya conocido no crea fila nueva, y así no
  hay ecos. Un cambio llega a un tercero a través de cualquiera.
- **Interrupciones**: se confirma al final de cada ronda; si se corta, se repite, y repetir es inocuo.
- **Contacto**: con los dos abiertos, la conexión TCP se mantiene y los cambios salen al momento.

### R-66. Unión y cifrado

- **Decision**:
  - **Código** de 8 dígitos con **SPAKE2** (`spake2` 0.4). Impide probar códigos sin conexión: cada intento exige hablar con el
    dispositivo, que admite 5.
  - **Canal** con **Noise** (`snow` 0.10): `XXpsk3` al unir, con la clave de SPAKE2, y `XX` después. Cada dispositivo tiene un
    par de claves propio y la lista de miembros guarda las públicas.
- **Medido**: el prototipo une con el código correcto y rechaza el que difiere en un dígito.
- **Por qué no una clave única del grupo**: retirar un dispositivo obligaría a cambiarla en todos, también en los apagados.
  Con claves por dispositivo basta con quitarlo de la lista de miembros.
- **Límite conocido**: un dispositivo retirado aún puede hablar con otro que no se haya enterado. Se explica al retirarlo.
- **Secretos**: `SecretStore` pasa a recibir un `SecretId` (lista, guía de la lista, guía declarada, identidad). Los nombres
  actuales (`playlist-<id>`) no cambian.
- **Dependencias nuevas**: ambas MIT o Apache-2.0 y mantenidas. La criptografía no se escribe a mano. Ninguna ha pasado, que
  sepamos, una auditoría formal: se comprobará su documentación al incorporarlas y se anotará. Arrastran dos versiones de
  `curve25519-dalek` (avisa `cargo-deny`, no bloquea).
- **Alternatives considered**: TLS con certificados propios (hay que generarlos y sustituir la verificación); un código
  largo sin SPAKE2 (al menos 16 caracteres con el mando); comparar números en las dos pantallas (contradice FR-020).

### R-67. Encontrarse en la red

- **Decision**: anuncio propio por UDP multicast con la biblioteca estándar, cada 10 s mientras falte algún miembro, y además
  un intento a la última dirección conocida. El anuncio lleva un número aleatorio y una etiqueta que solo reconoce el grupo; el
  nombre del dispositivo se ve únicamente mientras se muestra un código.
- **Android**: recibir multicast exige `WifiManager.MulticastLock` (consultado), que gasta batería: se toma con la aplicación en
  primer plano y se suelta al salir. Permiso `CHANGE_WIFI_MULTICAST_STATE`.
- **Permiso de red local** (consultado): Android 17 lo exige a las aplicaciones con `targetSdk` 37. Con el 36 actual, el acceso
  va incluido en `INTERNET`. **Subir a 37 obligará a pedir `ACCESS_LOCAL_NETWORK`**, también para listas servidas en casa.
  [Fuente](https://developer.android.com/privacy-and-security/local-network-permission).
- **Cortafuegos**: basta con que uno de los dos acepte conexiones, porque ambos intentan abrirla. Si se cruzan, se mantiene la
  iniciada por el identificador menor. Puertos: 47853 UDP y TCP.
- **Reintentos** (principio IX): tres, a 1, 2 y 4 s; después, solo al oír un anuncio.
- **Riesgo principal del bloque**: routers que no pasan multicast entre cable y wifi. Se prueba **antes** de construir lo demás.
  Si falla, la alternativa es `mdns-sd` 0.23, que gestiona varias interfaces a cambio de siete dependencias.

### R-68. Listas de archivo

- **Decision**: la configuración lleva el hash y el tamaño del contenido; quien no lo tenga lo pide por la misma conexión, en
  trozos binarios, sin base64. Se guarda como el archivo importado de Android y la lista recuerda el dispositivo de origen. Límite: 64 MB; una lista
  mayor se queda en su dispositivo y se indica.

### R-69. Archivo de copia de seguridad

- **Decision**: extensión `.tolocha`; cabecera legible con marca, versión y parámetros, y contenido comprimido con gzip y cifrado
  con ChaCha20-Poly1305. La clave sale de la contraseña con **Argon2id** (19 MiB, 4 pasadas; medido: 30 ms con 3).
- **Dependencias nuevas**: `argon2` 0.6 (la biblioteca estándar no deriva claves; una función rápida haría débil una contraseña de 8
  caracteres). `chacha20poly1305` 0.11 y `getrandom` 0.4 ya llegan con `snow`.
- **Por trozos de 1 MiB** (construcción STREAM), para no tener la copia entera en memoria: con listas de archivo puede llegar a 1 GB y
  el presupuesto es de 250 MB. El total se comprueba al exportar.
- **19 MiB y no 64**: exportar durante la reproducción no debe rebasar los 250 MB. Los parámetros van en la cabecera y se pueden subir.
- **JSON por dentro**: admite campos nuevos sin romper los archivos antiguos (FR-051). `postcard` no.
- **Fecha y dispositivo** están cifrados: se muestran tras la contraseña (FR-047).

### R-70. Importar

- **Decision**: leer y validar todo, y aplicarlo en **una** transacción. «Combinar» usa R-64; lo borrado después de la copia se
  recupera con una marca nueva. «Sustituir» borra e inserta en la misma transacción.
- **Credenciales**: el almacén seguro no entra en la transacción. Se escriben antes, con identificadores nuevos, y si la
  transacción falla se borran. Un cierre entre medias deja, como mucho, entradas sin lista, que se limpian al arrancar.

### R-71. Elegir y guardar archivos

- **Decision**: `FilePicker` añade `pick_backup` y `save_backup`, que devuelve un destino donde se escribe por flujo y se confirma o se
  descarta. En escritorio es un temporal junto al destino que se renombra; en Android, un temporal ya cifrado en la caché privada que se
  copia al documento elegido, y si falla se borran ambos. En escritorio, `rfd`; en Android, `ACTION_OPEN_DOCUMENT` y
  `ACTION_CREATE_DOCUMENT`. Se captura `ActivityNotFoundException`, que hoy no se trata, para los televisores sin selector.

## Resumen de dependencias

| Crate | Bloque | Ya se compila | Entra en |
|---|---|---|---|
| `webbrowser` 1.2 | C | Sí, en Linux y Windows | `tolocha-app` |
| `serde_json` 1 | C, B y D | Sí, en todas (ya lo usa `tolocha-store`) | `tolocha-core`, `tolocha-sync` |
| `quick-xml` 0.43 | A | No (otra versión, solo al compilar en Linux) | `tolocha-core` |
| `flate2` 1.1, `chrono` 0.4 | A | Sí | `tolocha-store`, `tolocha-ui` |
| `snow` 0.10, `spake2` 0.4 | B | No | `tolocha-sync` |
| `argon2` 0.6 | D | No | `tolocha-store` |
| `chacha20poly1305` 0.11, `getrandom` 0.4 | B y D | Llegan con `snow` | `tolocha-store`, `tolocha-sync` |

## Dependencias criptográficas al incorporarlas (2026-12-23)

- `chacha20poly1305` 0.11.0 (RustCrypto): su documentación cita una auditoría de NCC Group sin hallazgos relevantes.
- `argon2` 0.6.0 (RustCrypto): no consta ninguna auditoría en su documentación. Se usa solo para derivar la clave de la copia.
- `getrandom` 0.4: ya presente en el árbol.

## Al incorporar `snow` y `spake2`

- `snow` 0.10.3 (Apache-2.0 o MIT) declara en su documentación que **no ha pasado ninguna auditoría formal**.
- `spake2` 0.4.0 (MIT o Apache-2.0), de RustCrypto, advierte que **no ha pasado una auditoría independiente**. Hay una 0.5.0
  previa; no se usa mientras no sea estable.
- **Miembros**: la retirada de un miembro es definitiva (así un equipo retirado no vuelve por sí solo). Por eso cada unión usa
  claves nuevas y el miembro se identifica por equipo y clave pública.

## Avisos de seguridad aceptados en la 0.5.0 (2026-12-23)

`deny.toml` contiene dos excepciones, que hay que revisar en cada versión:

- **RUSTSEC-2026-0620** (`curve25519-dalek` 4.1.3, a través de `spake2` 0.4.0): resultados incorrectos con AVX-512. En
  esa versión solo se activa al compilar con Rust *nightly*; los paquetes se compilan con el estable. La corrección
  está en la 5.1.0, que solo admite la prepublicación `spake2` 0.5. Se quita cuando salga la 0.5 definitiva.
- **RUSTSEC-2026-0543** (`chrono`): sin mantenimiento, sin fallos conocidos. Slint también la usa, así que cambiarla aquí
  no la quitaría de la aplicación.

## Fallos hallados al probar la 0.5.0 (2026-12-24)

### R-70. Vídeos a medias que no arrancan

Medido con películas de 2 horas (2,8 GB) y un servidor de velocidad limitada, pidiendo el minuto 80:

| Formato | 12 Mbit/s | 4 Mbit/s | 3 Mbit/s |
|---|---|---|---|
| MKV | 2,5 s | 2,7 s | 1,1 s (fotograma clave) |
| MP4 con el índice al final | 5,2 s | 10,6 s | 11,4 s |
| AVI de más de 2 GB | 29 s | sin medir | más de 60 s |

- mpv ya pide solo los datos desde el punto, y con sus opciones por defecto tarda lo mismo que con las nuestras. Lo que
  más tarda es el índice de MP4 y AVI, que hay que tener entero antes de saltar (4 MB en esa película).
- El corte de 10 segundos (`OPEN_TIMEOUT`) caía justo antes de la primera imagen y «Reintentar» lo repetía. Hypnotix,
  también sobre mpv, no corta nunca.
- `network-timeout` valía 10 segundos. Si un salto lo agota, FFmpeg vuelve a la conexión anterior y descarga seguido hasta
  el punto: el «tiene que cargar todo hasta que llega» que describe el usuario. **Decisión**: 30 segundos en vídeos.
- El salto exacto descarga y descarta desde el fotograma clave: 1,3 s más a 4 Mbit/s. **Decisión**: fotograma clave al
  continuar y en saltos de 60 segundos o más; los cortos siguen exactos o podrían no moverse.
- **Límites**: sin saltos en el servidor o sin índice en el archivo no hay otro camino que descargarlo. Si el servidor
  admite una sola conexión, FFmpeg abre la nueva antes de cerrar la anterior y el salto puede rechazarse, igual que en
  los demás reproductores basados en mpv.

### Otros

- **Descuadres**: al cerrar se esperan 400 ms fijos sin comprobar que el otro haya confirmado, y al arrancar se puede
  abrir un vídeo antes de recibir la posición nueva. Tras 30 segundos se guarda la antigua con una marca más reciente, y
  esa gana en todos.
- **Desde el principio y quitar la marca**: ya existen en el menú contextual (clic derecho, tecla Menú, OK mantenido o
  pulsación larga). El problema es que no se descubren.
