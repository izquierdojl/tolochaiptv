# Data Model: Guía, datos compartidos, copia de seguridad y «Acerca de»

Amplía los modelos de [001](../001-iptv-player-mvp/data-model.md), [003](../003-player-controls/data-model.md) y
[004](../004-video-files/data-model.md). Lo no citado no cambia.

**Nombres**: las tareas citan los campos como `Entidad.campo`. Las entidades que son tablas llevan el nombre de la tabla
(`playlists.guide_mode`, `sync_items.seq`); las demás, el del tipo (`Release.notes`, `Stamp.ms`). Los ajustes son `Settings.*`.

## Bloque C: versiones publicadas (`tolocha-core::release`)

| Tipo | Campos |
|---|---|
| `Version` | `major`, `minor`, `patch`; se lee con o sin `v`; con sufijo (`-rc1`) no se ofrece |
| `Release` | `version`, `published_at`, `page_url`, `notes` (texto sin Markdown), `apk: Option<Apk>` |
| `Apk` | `url`, `size`, `sha256: Option` |
| `CheckResult` | `Newer(Release)`, `UpToDate`, `Failed(motivo)` |

**Direcciones**: solo se aceptan de `https://github.com/izquierdojl/tolochaiptv/`; cualquier otra se descarta.

**Ajustes nuevos** (tabla `settings`, sin migración): `update_check` (falso), `update_checked_at`, `update_notified_version`.

```text
Inactiva ──Buscar──► Comprobando ──► Al día | Fallida | Nueva
Nueva ──Actualizar (Android)──► Descargando ──► Verificando ──► Instalador del sistema
Descargando ──cancelar | corte──► Nueva          Verificando ──no válido──► Nueva, con el motivo
```

El archivo `updates/update.apk` de la caché se borra al entregarlo, al cancelar y al arrancar.

## Bloque A: guía

### Lista

Columnas nuevas en `playlists`, migración 0004:

| Columna | Notas |
|---|---|
| `guide_mode` | `ask` (listas anteriores a la 0.5.0: sin decidir, no se descarga), `auto` (la declarada), `custom` u `off` |
| `guide_url`, `guide_redacted`, `guide_has_secret` | La indicada por el usuario |
| `guide_declared_url`, `guide_declared_redacted`, `guide_declared_has_secret` | La de la cabecera de la lista |
| `guide_success_at`, `guide_outcome` | Último éxito y último resultado |
| `guide_attempted_at`, `guide_attempts` | Último intento y fallos seguidos. `guide_attempts` vuelve a 0 con un éxito o 24 h después de `guide_attempted_at` |

```text
ask ──se detecta guía──► ofrecimiento ──Activar──► auto     ──Ahora no──► off
lista nueva ──guardar con la opción marcada──► auto     ──sin marcar──► off
```

Una dirección con credenciales nunca se guarda en `*_url`, igual que `source_url`.

### Archivo `guides/<id>.sqlite`

| Tabla | Columnas | Clave |
|---|---|---|
| `meta` | `version`, `built_at` | |
| `guide_channels` | `n`, `guide_id` | `n` |
| `links` | `match_kind` (`id` o `name`), `match_value`, `n` | `(match_kind, match_value)` |
| `programmes` | `n`, `start`, `stop` (UTC, segundos), `title`, `subtitle`, `descr`, `category`, `season`, `episode` | `(n, start)`, sin rowid |

- **Reglas al construir**: `stop` ausente → comienzo del siguiente; sin siguiente, se descarta. `stop ≤ start` → se descarta.
  Solape → el anterior termina donde empieza el siguiente. Fuera de −24 h a +7 días → se descarta.
- **Reglas al leer**: actual = mayor `start ≤ t` con `stop > t`. Hueco → «Sin información».
- Un archivo de otra versión se borra y se renueva.

### En memoria

`NowNext`: por canal de la guía, `current` y `next` (título, comienzo y fin). `Programme`: ficha completa, se lee al abrirla.

## Bloque B: datos compartidos

### Marca (`tolocha-core::sync::clock::Stamp`)

`Stamp { ms, counter, device }`, orden lexicográfico. Al crear: `ms = máx(reloj, último ms)`; si no avanza, sube el contador. Al
recibir: el último pasa a ser el máximo de ambos.

### Elementos

| Clase | Clave | Valor |
|---|---|---|
| `list` | — | Nombre, origen, User-Agent, Referer, política, `guide_mode` y guía propia. Si es de archivo: nombre, hash, tamaño y dispositivo de origen |
| `favorite` | `ChannelKey` | Último nombre conocido |
| `favorite_order` | — | Secuencia de claves |
| `hidden_group` | Grupo normalizado | — |
| `history` | `ChannelKey` | Momento y último nombre |
| `history_clear` | — | Todo lo de historial y progreso con marca menor queda borrado |
| `progress` | `ChannelKey` | Posición, duración y estado |
| `track` | `ChannelKey` | Pistas elegidas |
| `member` | Dispositivo | Clave pública, nombre, plataforma y versión |

Cada lista tiene un `uid` aleatorio de 16 bytes, igual en todos los dispositivos.

**Combinar** (`merge`): gana la marca mayor. Debe ser conmutativo, asociativo e idempotente. Además:

1. El borrado de una lista es definitivo para su `uid`: gana sea cual sea la marca y se lleva todos sus elementos. Recuperarla
   crea otro `uid`.
2. Un `member` borrado no vuelve; para unirse otra vez se crea otra identidad.
3. `history` y `progress` por debajo del horizonte de la lista y desconocidos se ignoran (R-64).
4. Dos listas con el mismo nombre: la de `uid` mayor recibe « (2)», y ese cambio se propaga.

### Al unirse

Se hace una sola vez, en el dispositivo que se une, tras recibir el estado del grupo y antes de enviar nada (`join_merge`):

| El que se une | El grupo | Resultado |
|---|---|---|
| Vivo | Vivo | Marca mayor |
| Vivo | Borrado, o anterior a su `history_clear` | Sigue vivo, con marca nueva. Una lista recibe otro `uid` |
| Borrado | Vivo | Vivo; el borrado propio se olvida |
| Vivo | No existe | Vivo |

Al dejar un grupo se conservan los datos; los borrados posteriores no afectan a nadie, aunque después se vuelva.

### Listas equivalentes, al unirse o importar

La lista entrante cuya dirección, o cuyo contenido si es de archivo, coincide con una existente adopta el `uid` del grupo; sus
elementos se combinan. Las direcciones se comparan dentro del canal cifrado y no se guardan huellas de ellas.

Al importar con «Combinar», lo que esté borrado localmente vuelve con marca nueva; una lista borrada, con otro `uid`.

### Migración 0005

| Tabla | Columnas | Notas |
|---|---|---|
| `playlists` | añade `uid`, `origin_device`, `horizon` | `uid` se genera para las existentes |
| `sync_items` | `list_uid` (16 bytes a cero para `member`, que no pertenece a ninguna lista), `kind`, `key`, `ms`, `n`, `device`, `deleted`, `seq` | `ms`, `n` y `device` guardan `Stamp.ms`, `Stamp.counter` y `Stamp.device`. Clave `(list_uid, kind, key)`; índice por `seq`. Los valores siguen en sus tablas |
| `sync_peers` | `device`, `sent_seq`, `last_contact`, `last_address` | |

- Los datos existentes reciben como marca su propia fecha si la tienen (historial) y, si no, la más antigua posible: al unir,
  cualquier cambio posterior gana.
- La marca se escribe en la **misma transacción** que el dato, dentro de los métodos actuales de `Store`.
- Al actualizar desde la 0.4.0 se aplican seguidas la 0004 y la 0005. Antes de la primera se guarda una copia de la base de datos,
  `tolocha.sqlite.before-0.5.0`, que se borra a los 30 días.

### Dispositivo y grupo

La clave de un elemento miembro es `dispositivo:clave pública`, en hexadecimal; al dejar el grupo se generan claves
nuevas. `playlists.origin_hash` guarda el contenido que el origen de una lista recibida anuncia.

Identidad en el almacén seguro (`Identity`): `device`, `private_key`, `public_key`, `group_id` y `announce_key`; las dos últimas, solo en
un grupo. Ajustes: `device_name` (por defecto, el
nombre del equipo o del modelo) y `sharing`.

```text
Sin compartir ──Mostrar código──► Esperando (10 min, 5 intentos) ──unión──► En grupo
Sin compartir ──Escribir código──► Uniendo ──► En grupo
En grupo ──Dejar de compartir | retirado──► Sin compartir (conserva los datos)
```

**Estado visible**: al día, pendiente (sin contacto con alguno) o con problema (versión distinta, red, retirado).

## Bloque D: copia de seguridad

`Backup`: `format`, `app_version`, `created_at`, `device_name`, `settings`, `lists[]` con sus elementos y marcas, y el contenido de
las de archivo. No contiene miembros, identidad ni horizontes. Formato en [backup-format.md](./contracts/backup-format.md).

| Modo | Datos | Ajustes |
|---|---|---|
| Combinar | `merge`; lo borrado localmente después de la copia vuelve con marca nueva | Los actuales |
| Sustituir | Se borra todo y se inserta la copia. No disponible en un grupo | Los de la copia |
