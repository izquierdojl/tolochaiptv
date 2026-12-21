# Data Model: Endurecimiento y validación en Android TV

No cambia el esquema de SQLite ni el formato del snapshot del MVP
(`specs/001-iptv-player-mvp/data-model.md`). Cambian el destino de los secretos en Android, un tipo
de error y se añaden los registros de validación, que son documentos, no datos de la aplicación.

## Credencial protegida (`SecretStore`)

| Campo | Tipo | Reglas |
|---|---|---|
| clave | `playlist-<PlaylistId>` | servicio `io.github.izquierdojl.tolochaiptv`; una por lista con credenciales o token |
| valor | `SecretUrl` | la URL completa con credenciales; nunca en `Display`, registros ni errores |
| backend | `SecretBackend` | `System` (llavero o Keystore) u `OwnerOnlyFile` (`secrets.json`, 0600) |

**Estados de la migración** (R-24), evaluados en cada arranque:

```text
SoloArchivo ──(sonda del sistema OK)──▶ Migrando ──(todas verificadas)──▶ SoloSistema
     ▲                                     │
     └────────(alguna falla: se conserva el archivo, reintento al arrancar)┘
```

- En `Migrando`, `get` consulta el sistema y después el archivo; `put` y `delete` actúan sobre el
  sistema y también eliminan la entrada del archivo si existe.
- El archivo solo se borra cuando todas sus entradas se han leído de vuelta del sistema con el mismo
  valor.
- Si la sonda falla, se usa `OwnerOnlyFile` y se mantiene el aviso del MVP (`library.rs`).

## `FetchError::Certificate` (puerto en `tolocha-core`)

| Variante | Cuándo | Mensaje (resumen) |
|---|---|---|
| `Expired` | certificado caducado o aún no válido | "El certificado del servidor ha caducado" |
| `UnknownIssuer` | autofirmado o autoridad no reconocida | "El certificado no lo emite una autoridad reconocida" |
| `NameMismatch` | el nombre no coincide con el servidor | "El certificado es de otro servidor" |
| `Other` | resto de certificados inválidos | "El certificado del servidor no es válido" |

Todos los mensajes terminan con "La aplicación no permite continuar con certificados no válidos" y
nunca incluyen la URL. Un fallo de certificado no modifica el snapshot anterior (igual que el
resto de errores de descarga).

## Informe de validación (documento)

Se guarda en `specs/002-android-tv-hardening/validation.md`, una sección por dispositivo y versión.

| Campo | Contenido |
|---|---|
| Dispositivo | modelo, sistema y versión, memoria, arquitectura (`ro.product.cpu.abilist`), pantalla y frecuencia |
| Versión | versión de la app y commit |
| Batería | resultado por canal de prueba (ver abajo) |
| Medidas | memoria en reposo y a 1080p (máximo `RssAnon`), fps de interfaz, arranque, cambio de canal (mediana y p95) |
| Guía | secciones 1–5 de la guía rápida del MVP: superada o fallo con incidencia |
| Paridad | matriz de paridad con ratón/táctil, teclado y mando |
| Incidencias | enlace a cada incidencia abierta; las de memoria se marcan como bloqueantes (FR-005b) |

## Canal de prueba (batería)

| Campo | Valores |
|---|---|
| id | `B01`…`Bnn` |
| códec | H.264, HEVC (8 y 10 bits) |
| resolución | 720p, 1080p |
| fotogramas | 25, 50, 60 |
| transporte | HLS, MPEG-TS |
| origen | archivo local generado con FFmpeg y servido por HTTP en la red de casa, o emisión pública de prueba; nunca listas de proveedores |
| resultado | decodificación (hardware/software), reproduce sí/no, primer fotograma (s), observaciones |
