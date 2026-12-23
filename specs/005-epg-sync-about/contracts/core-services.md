# Contrato: servicios del núcleo (ampliación)

Amplía el [contrato de 001](../../001-iptv-player-mvp/contracts/core-services.md). Ninguno se espera en el hilo de la
interfaz: las respuestas llegan con un mensaje. Los errores no contienen direcciones.

## Bloque C

| Servicio | Comportamiento |
|---|---|
| `release::parse_latest(bytes) -> Result<Release>` | Puro. Rechaza borradores, versiones de prueba y direcciones ajenas al proyecto |
| `release::check(fetcher, versión actual)` | Una petición, sin reintentos, con un máximo de 10 s (SC-011) |
| `UpdateInstaller` (trait) | `support()`: `Link` en escritorio, `Install` en Android. `can_install()`, `open_permission()`, `install(ruta, sha256)` con resultado `Opened`, `Invalid`, `OtherSignature`, `Rejected` |
| `Links::open(url)` | Devuelve si se pudo abrir |

La dirección de consulta se puede cambiar **al compilar** con `TOLOCHA_RELEASES_URL`, solo para ensayos; no hay opción al ejecutar.

## Bloque A

| Servicio | Comportamiento |
|---|---|
| `SecretStore` | `put`, `get` y `delete` reciben `SecretId`: `Playlist(id)`, `Guide(id)`, `DeclaredGuide(id)`, `Identity`. Borrar una lista borra los tres suyos |
| `Library::load` | Además, guarda la dirección declarada por la lista |
| `Library::load_guide(id, cancel)` | Descarga, construye y sustituye. Un fallo solo anota el resultado. Con `guide_mode` `ask` u `off` no conecta |
| `GuideStore` (trait) | `replace(id, lector)`, `now_next(id, t)`, `day(id, canal, desde, hasta)`, `grid(id, canales, desde, hasta)`, `programme(id, canal, comienzo)`, `remove(id)` |
| `GuideScheduler::due(lista activa)` | Como mucho una al día con éxito y tres intentos fallidos (R-61). Usa `guide_success_at`, `guide_attempted_at` y `guide_attempts` |

## Bloques B y D

| Servicio | Comportamiento |
|---|---|
| `Store` | Los métodos que escriben datos compartidos anotan la marca en la misma transacción. Sus firmas no cambian |
| `ChangeLog` (trait) | `since(seq)`, `apply(elementos) -> Changed`, `peers()`, `acknowledge(dispositivo, seq)` |
| `merge` y `join_merge` | Puros. `join_merge` solo se usa al unirse (véase el modelo de datos) |
| `Changed` | Listas y clases afectadas, para refrescar solo eso, sin mover el foco (FR-033) |
| `Sharing` (`tolocha-sync`) | `start`, `stop`, `show_code`, `join(código)`, `remove(dispositivo)`, `leave`, `sync_now`, y eventos `State`, `CodeUsed`, `Changed` |
| `backup::export(contraseña, BackupSink)` | Escribe por flujo. `TooLarge` si pasa de 1 GB, antes de escribir |
| `backup::open(lector, contraseña) -> Preview` | Por flujo; el contenido de las listas de archivo va a temporales. Errores: `NotABackup`, `NewerFormat`, `WrongPasswordOrDamaged` |
| `backup::apply(preview, modo)` | Todo o nada (R-70) |
| `FilePicker` | Añade `pick_backup() -> lector` y `save_backup(nombre) -> BackupSink`; error `NoPicker` |
| `BackupSink` (trait) | `write`, `commit` y `discard`. Sin `commit` no queda ningún archivo en el destino (R-71) |
