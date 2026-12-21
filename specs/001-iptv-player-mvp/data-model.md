# Modelo de datos: TolochaIPTV MVP

**Feature**: [spec.md](./spec.md) · **Plan**: [plan.md](./plan.md)

Los nombres de tipos y campos están en inglés, como en el código. Los tipos del dominio viven en
`tolocha-core` (sin dependencias de UI, vídeo ni almacenamiento); su persistencia, en
`tolocha-store`.

## Visión general

```text
Settings (global, 1)
   └── active_playlist ──► Playlist (N)
                             ├── Group (N, orden de la lista)
                             │     └── Channel (N)
                             ├── Favorite (N, ordenados)   ──► ChannelKey
                             ├── HistoryEntry (≤ 50)       ──► ChannelKey
                             ├── HiddenGroup (N)           ──► nombre de grupo
                             └── PlaylistSecret (0..1, en almacén seguro)
LogoCacheEntry (N, compartida entre listas)
```

Favoritos, historial y grupos ocultos referencian **claves estables** (`ChannelKey`, nombre de
grupo), nunca índices ni URLs. Así sobreviven a las actualizaciones de la lista (FR-034).

## Entidades del dominio

### Playlist

| Campo | Tipo | Reglas |
|---|---|---|
| `id` | `PlaylistId(i64)` | Asignado por el almacén; inmutable |
| `name` | `String` | 1–80 caracteres tras recortar; único entre listas (sin distinguir mayúsculas) |
| `source` | `PlaylistSource` | `Url { redacted: String, secret: bool }` · `File { path: PathBuf }` (escritorio: referencia, se relee al actualizar) · `ImportedFile { original_name: String, stored: PathBuf }` (Android: copia privada en `files/imports/`, R-18) |
| `user_agent` | `Option<String>` | Por defecto para lista, logos y canales sin los suyos (FR-022b) |
| `referrer` | `Option<String>` | Ídem |
| `refresh` | `RefreshPolicy` | `OnStartup` · `Daily` · `Never`; por defecto `OnStartup` (URL) / `Never` (`File` e `ImportedFile`) (FR-007) |
| `last_success_at` | `Option<Timestamp>` | Última carga correcta |
| `last_attempt` | `Option<LoadOutcome>` | Resultado del último intento (ver más abajo) |
| `last_used_at` | `Timestamp` | Para elegir la lista activa al eliminar la actual (historia 6) |
| `content_hash` | `Option<[u8; 32]>` | Huella BLAKE3 del contenido descargado (R-19); si no cambia, se omite el reprocesado |

**Origen y credenciales (FR-045, FR-046)**: si la URL contiene credenciales (userinfo, o parámetros
de consulta como `username`, `password`, `token`, `key`, `auth`), la URL completa se guarda solo
como `PlaylistSecret` en el almacén seguro (o en el archivo de reserva solo del propietario) y la
tabla de listas guarda únicamente la forma redactada. `PlaylistSource` implementa `Display` y
`Debug` de forma **siempre redactada**; la URL completa solo existe en un tipo `SecretUrl` que no
implementa `Display`, y su `Debug` imprime `SecretUrl(****)`.

### LoadOutcome

`Ok { channels: u32, skipped: u32, duplicates: u32 }` ·
`Failed { reason: LoadError, at: Timestamp }`.
`LoadError` = `Unreachable` · `Timeout` · `HttpStatus(u16)` · `NotM3u` · `Empty` · `Io` ·
`Cancelled`. Un fallo nunca reemplaza el contenido anterior válido.

### Group

| Campo | Tipo | Reglas |
|---|---|---|
| `name` | `GroupName(String)` | Del atributo `group-title` (o `#EXTGRP`); vacío o ausente → nombre vacío (grupo sin nombre); la interfaz muestra la etiqueta traducida "Sin grupo" |
| `position` | `u32` | Orden de primera aparición en la lista |
| `channel_range` | `Range<u32>` | Rango de índices de sus canales en el vector de canales del snapshot |

Los grupos especiales (`Favorites`, `Recent`, `Ungrouped`) son variantes de `GroupRef`, no filas
almacenadas. Orden de presentación (FR-011): Favoritos, Vistos recientemente, grupos por `position`
y `Sin grupo` al final. Los grupos ocultos o vacíos no se presentan.

### Channel

| Campo | Tipo | Reglas |
|---|---|---|
| `index` | `u32` | Posición en la lista completa (base 0) |
| `name` | `String` | Título tras la coma de `#EXTINF` (o `tvg-name` si el título está vacío); obligatorio |
| `url` | `StreamUrl` | Obligatoria; si contiene credenciales se redacta al mostrarla o registrarla |
| `group` | `u32` | Índice del grupo |
| `logo` | `Option<String>` | `tvg-logo`; solo `http(s)` |
| `tvg_id` | `Option<String>` | Recortado; vacío → `None` |
| `number` | `u32` | `tvg-chno` si es entero positivo y único; si no, `index + 1` (FR-016) |
| `user_agent` | `Option<String>` | De `#EXTVLCOPT:http-user-agent` o atributo `http-user-agent`/`user-agent` |
| `referrer` | `Option<String>` | De `#EXTVLCOPT:http-referrer` o atributo `http-referrer`/`referer` |
| `protocol` | `StreamProtocol` | `Http` · `Hls` · `MpegTs` · `Unsupported(String)` (FR-022a), deducido de esquema y extensión |
| `key` | `ChannelKey` | Identidad estable, calculada al parsear |
| `search_key` | `String` | Nombre normalizado para búsqueda (ver normalización) |

**Duplicados**: mismo `name` y misma `url` en el mismo grupo → se conserva la primera aparición y se
cuenta en `duplicates`.

### ChannelKey (identidad estable, FR-034)

Enumeración serializada como texto:

1. `id:<tvg_id>` si el `tvg_id` existe y es **único** en esa lista.
2. Si no, `name:<base>` donde `base` = nombre normalizado sin sufijos de calidad.
3. Si dos canales comparten `base`, el desempate es `name:<base>#<grupo normalizado>` y, si
   persiste, `name:<base>#<grupo>#<n>`, donde `n` es el orden de aparición (1, 2…) dentro de ese
   grupo.

**Normalización de nombre** (`normalize_name`): NFKD, eliminar marcas combinantes, pasar a
minúsculas, sustituir signos de puntuación y separadores por un espacio, colapsar espacios y
recortar. **Sufijos de calidad eliminados** (como tokens completos al final, repetidamente): `hd`,
`fhd`, `uhd`, `sd`, `4k`, `8k`, `hevc`, `h265`, `1080p`, `1080i`, `720p`, `576p`, `576i`, `480p`,
`50fps`, `60fps`. Si al quitar sufijos el nombre quedara vacío, se conserva el último token.

**Conciliación al actualizar**: las claves antiguas de favoritos, historial y grupos ocultos se
buscan en el nuevo snapshot. Si una clave `name:<base>#…` ya no tiene desempate (el duplicado ha
desaparecido), se acepta la coincidencia por `name:<base>`. Las claves sin coincidencia pasan a
`NotAvailable` (FR-035).

### Favorite

| Campo | Tipo | Reglas |
|---|---|---|
| `playlist_id` | `PlaylistId` | |
| `key` | `ChannelKey` | Único por lista |
| `position` | `u32` | Orden definido por el usuario (FR-029); compacto 0..n |
| `last_known_name` | `String` | Para mostrar el favorito como "No disponible" (FR-035) |
| `state` | derivado | `Available(channel_index)` · `NotAvailable`, calculado contra el snapshot vigente |

### HistoryEntry

| Campo | Tipo | Reglas |
|---|---|---|
| `playlist_id` | `PlaylistId` | |
| `key` | `ChannelKey` | Único por lista: reproducir de nuevo actualiza `played_at` |
| `played_at` | `Timestamp` | Orden descendente |
| `last_known_name` | `String` | |

Máximo de 50 entradas por lista: al insertar la 51.ª se elimina la más antigua (FR-030).

### HiddenGroup

| Campo | Tipo | Reglas |
|---|---|---|
| `playlist_id` | `PlaylistId` | Se borra en cascada con la lista |
| `group_norm` | `String` | Nombre del grupo normalizado con `normalize_name` (sin quitar sufijos de calidad); único por lista. `Sin grupo` se representa como cadena vacía |

Excluye el grupo de la navegación, el zapping y la búsqueda (FR-038, FR-027), y sobrevive a las
actualizaciones al buscarse por nombre normalizado.

### PlaybackEvent (salida de la sesión)

`Played { playlist_id, key: ChannelKey, name: String, at: Timestamp }` se emite al recibir
`FirstFrame`. El historial (US5) lo persiste; la sesión no escribe en el almacén.

### LogoCacheEntry

| Campo | Tipo | Reglas |
|---|---|---|
| `url_hash` | `[u8; 32]` | Huella BLAKE3 de la URL del logo (la URL no se guarda en claro; R-19) |
| `file` | ruta relativa | `logos/<url_hash en hex>.<png|jpg>` (la extensión sale del contenido: Slint elige el decodificador por ella; otros formatos se rechazan): bytes originales tal como se descargaron, ≤ 512 KB; uno mayor se rechaza y queda `Failed` (R-20) |
| `size_bytes` | `u32` | |
| `last_used_at` | `Timestamp` | Expulsión LRU cuando la caché supera su límite (por defecto 64 MB) |
| `status` | `Ok` · `Failed { at }` | Un fallo no se reintenta en 24 h (caso límite de logo roto) |

### Settings (global)

| Campo | Tipo | Por defecto |
|---|---|---|
| `language` | `Language` (`Es` · `En`) | Idioma del sistema (R-21) si es `es`/`en`; si no, `En` (FR-036) |
| `startup_channel` | `StartupChannel` (`None` · `LastWatched`) | `None` (FR-037) |
| `active_playlist` | `Option<PlaylistId>` | |
| `insecure_secret_warning_shown` | `bool` | `false`; se pone a `true` al mostrar el aviso (FR-046, SC-012) |

## Estructuras derivadas (en memoria)

### PlaylistSnapshot

Resultado inmutable del parseo de una lista, compartido entre hilos (`Arc<PlaylistSnapshot>`):
`channels: Vec<Channel>` ordenados por grupo y luego por aparición, `groups: Vec<Group>`,
`by_key: HashMap<ChannelKey, u32>`, `by_number: HashMap<u32, u32>`, y `report: LoadOutcome`. Se
serializa como caché binaria versionada para el arranque en frío (ver [research.md](./research.md),
R-07). Una actualización construye un snapshot nuevo y lo publica de forma atómica; la UI nunca ve
un estado intermedio.

### SearchIndex

Construido a partir del snapshot en segundo plano: `search_key` de cada canal concatenado en un
único búfer con offsets y un índice de trigramas → lista de canales. Consulta: coincidencias
exactas/subcadena y, en consultas de 4 o más caracteres, distancia de edición acotada (≤ 1, o ≤ 2
desde 8 caracteres) sobre los candidatos de trigramas. Orden: exacta > empieza por > contiene >
aproximada, y a igualdad, por número de canal (FR-025).

## Máquinas de estado

### Carga de lista

```text
Idle ──add/refresh──► Fetching ──bytes──► Parsing ──ok──► Reconciling ──► Published
  ▲                      │  ▲               │                                │
  │                      │  └─(streaming)───┘                                │
  └──── Failed ◄─────────┴── error/timeout/cancel ◄──────────────────────────┘ (el snapshot previo sigue vigente)
```

### Reproducción (FR-017, FR-019, FR-020)

```text
Stopped ──play(ch)──► Opening ──primer fotograma──► Playing
                        │ 10 s sin imagen / error            │ corte de red / EOF inesperado
                        ▼                                    ▼
                      Failed ◄──── 3 intentos agotados ── Reconnecting(n=1..3; espera 1, 2, 4 s)
                        │                                    │ recuperado
                        └─ retry ─► Opening                  └──────────► Playing
Cualquier estado ──play(otro)/stop──► cancela temporizadores y reintentos ──► Opening/Stopped
Unsupported(protocolo) ──► Failed(UnsupportedFormat) sin abrir conexión
```

## Esquema de persistencia (SQLite, `tolocha-store`)

```text
schema_version(version INTEGER)
playlists(id PK AUTOINCREMENT, name, name_key UNIQUE, source_kind, source_url,
          source_redacted, has_secret, file_path, original_name, user_agent, referrer,
          refresh_policy, last_success_at, last_outcome, last_used_at, content_hash)
favorites(playlist_id FK→playlists ON DELETE CASCADE, key, position, last_known_name,
          PRIMARY KEY(playlist_id, key))
history(playlist_id FK ON DELETE CASCADE, key, played_at, last_known_name,
        PRIMARY KEY(playlist_id, key))
hidden_groups(playlist_id FK ON DELETE CASCADE, group_norm, PRIMARY KEY(playlist_id, group_norm))
logo_cache(url_hash PK, file, size_bytes, last_used_at, status, failed_at)
settings(key PK, value)
```

- `name_key` es el nombre en minúsculas (Unicode); garantiza la unicidad sin distinguir
  mayúsculas también fuera de ASCII, cosa que `COLLATE NOCASE` no hace.
- `source_url` guarda la URL completa **solo** si no lleva credenciales; si las lleva queda en
  `NULL`, y la URL vive únicamente en el almacén de secretos. `source_redacted` es siempre la forma
  que se muestra.
- `last_outcome` es texto compacto: `ok|canales|ignoradas|duplicadas` o
  `failed|motivo|instante`.
- El contenido de los canales **no** se guarda en SQLite: vive en el snapshot binario por lista
  (`snapshots/<playlist_id>.bin`), escrito en un archivo temporal y renombrado de forma atómica.
- La caché de logos vive en `logos/` dentro del directorio de caché de la plataforma.
- Los secretos nunca están en SQLite (ver `PlaylistSecret` en el contrato de almacenamiento).
- Las migraciones se aplican en orden según `schema_version` al abrir la base de datos.
