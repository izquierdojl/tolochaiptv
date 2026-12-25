---

description: "Lista de tareas de la especificación 005: guía, datos compartidos, copia de seguridad y «Acerca de»"
---

# Tasks: Guía, datos compartidos, copia de seguridad y «Acerca de»

**Input**: Documentos de diseño en `specs/005-epg-sync-about/`

**Prerequisites**: [plan.md](./plan.md), [spec.md](./spec.md), [research.md](./research.md),
[data-model.md](./data-model.md), [contracts/](./contracts/), [quickstart.md](./quickstart.md)

**Tests**: OBLIGATORIOS (constitución, principio IV, y plan.md). Se escriben primero y DEBEN fallar
antes de implementar. Lo visual se valida a mano y se anota en `validation.md`.

**Organization**: Tareas agrupadas por historia de usuario y en el orden de trabajo de
plan.md, no en el de las prioridades (que en spec.md son relativas a cada bloque): «Acerca de» (US6, US7),
guía (US1, US2, US3), copia (US8) y datos compartidos (US4, US5). Todo se publica junto en la **0.5.0**. US8 va antes que US4 porque ejercita la
combinación sin red.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Puede ejecutarse en paralelo con las tareas [P] contiguas (archivos distintos, sin dependencias
  pendientes)
- **[Story]**: Historia de usuario de spec.md: US1 ahora y después, US2 programación de un canal, US3
  parrilla, US4 compartir, US5 continuar en otro dispositivo, US6 versión nueva, US7 obtenerla, US8 copia
- Las rutas son relativas a la raíz del repositorio
- Los textos nuevos de cada tarea de interfaz van en los dos idiomas, en
  `crates/tolocha-ui/i18n/{es,en}/LC_MESSAGES/tolocha-ui.po`
- La interfaz usa solo los tokens de `crates/tolocha-ui/ui/theme.slint`
- Cada pantalla o acción nueva funciona con ratón o toque, teclado y mando
  ([input-actions.md](./contracts/input-actions.md))
- Ninguna red, disco ni cifrado en el hilo de la interfaz; las respuestas llegan con un mensaje
- **(usuario)**: la ejecuta el usuario (hardware, claves de firma, CI o decisión externa)

---

## Phase 1: Setup (línea base y registro de validación)

- [X] T001 Antes de cambiar código, crear `specs/005-epg-sync-about/validation.md` con los pasos de quickstart.md (por bloque, dispositivo y forma de entrada) y anotar `--bench-startup`, `--bench-zap` y `--mem` (lista de 50.000) de una compilación de producción del `dev` actual
- [ ] T002 **(usuario)** Tomar la misma línea base en la caja Android TV con la 0.4.0 publicada (`--bench-startup`, `--bench-zap` y `--mem`, lista de 50.000) y anotarla en `specs/005-epg-sync-about/validation.md`, para poder comprobar allí la regresión del 10 %

---

## Phase 2: Foundational (prerrequisitos comunes)

**Purpose**: Lo único que comparten todos los bloques: Ajustes admite filas nuevas sin renumerar.

- [X] T003 Ajustar `crates/tolocha-ui/tests/action_parity.rs` y `crates/tolocha-ui/tests/ui_keys.rs` para que las filas de Ajustes se identifiquen por nombre (`SettingsBridge.focused`, contracts/input-actions.md, "Ajustes"); deben fallar
- [X] T004 Cambiar las filas numeradas de Ajustes por filas con nombre en `crates/tolocha-ui/src/controllers/settings.rs` y `crates/tolocha-ui/ui/views/settings.slint`, sin cambiar lo que se ve (depende de T003)

**Checkpoint**: `cargo test --workspace` en verde.

---

# Bloque C: «Acerca de»

## Phase 3: User Story 6 - Saber qué versión tengo y si hay otra (Priority: P2)

**Goal**: Página «Acerca de», comprobación a petición y aviso opcional al arrancar.

**Independent Test**: Abrir la página y buscar con una versión anterior a la publicada, con la última y sin
conexión; comprobar los tres resultados y que abrirla no provoca conexiones (quickstart.md, bloque C, pasos 1 a 3).

### Tests (escribir primero, deben fallar)

- [X] T005 [P] [US6] Crear `scripts/release-server.py` (solo biblioteca estándar): `--version`, `--apk`, `--port` y modos 403, respuesta mal formada y corte, con la forma de la respuesta de R-53
- [X] T006 [P] [US6] Escribir `crates/tolocha-core/tests/release.rs`: lectura con y sin `v`, sufijos no ofrecidos (`data-model.md` `Version.major`, `Version.minor`, `Version.patch`), comparación (local mayor = al día), borradores y versiones de prueba, direcciones ajenas rechazadas (`data-model.md` `Release.page_url`, `Apk.url`), novedades sin Markdown y sin lo que sigue a `---` (`data-model.md` `Release.notes`), sin APK y sin huella (`data-model.md` `Release.apk`, `Apk.sha256`, `Apk.size`), `CheckResult` y límite de 10 s sin reintentos; propiedades: ninguna entrada provoca pánico
- [X] T007 [P] [US6] Ampliar `crates/tolocha-store/tests/settings.rs` con `data-model.md` `Settings.update_check` (falso por defecto), `Settings.update_checked_at` y `Settings.update_notified_version`
- [X] T008 [P] [US6] Ampliar `crates/tolocha-app/tests/no_unsolicited_network.rs` (arrancar y abrir «Acerca de» no conecta; con el aviso activado, como mucho una consulta al día) y `crates/tolocha-app/tests/privacy.rs` (la petición solo lleva el `User-Agent`, FR-038)
- [X] T009 [P] [US6] Escribir `crates/tolocha-ui/tests/about.rs` para el controlador: estados de `data-model.md` (bloque C), aviso una vez por versión sin mover el foco ni detener la reproducción, fecha de la última comprobación y teclas de contracts/input-actions.md, "Acerca de"; ampliar `crates/tolocha-ui/tests/action_parity.rs` con la página

### Implementación

- [X] T010 [US6] Implementar `Version` (`data-model.md` `Version.major`, `Version.minor`, `Version.patch`), `Release` (`Release.version`, `Release.published_at`, `Release.page_url`, `Release.notes`, `Release.apk`), `Apk` (`Apk.url`, `Apk.size`, `Apk.sha256`), `CheckResult`, `parse_latest` y `check` en `crates/tolocha-core/src/release.rs` y exportarlos en `crates/tolocha-core/src/lib.rs`, con `serde_json` y la dirección de R-53, sustituible solo al compilar con `TOLOCHA_RELEASES_URL` (contracts/core-services.md; la compilación de ensayo admite además las direcciones de ese servidor) (depende de T006)
- [X] T011 [US6] Añadir `data-model.md` `Settings.update_check`, `Settings.update_checked_at` y `Settings.update_notified_version` en `crates/tolocha-core/src/model.rs` y `crates/tolocha-store/src/store.rs`, en la tabla `settings`, sin migración (depende de T007)
- [X] T012 [US6] Crear `crates/tolocha-ui/src/controllers/about.rs` y `crates/tolocha-ui/ui/views/about.slint`: emblema, versión, sistema, licencia, componentes de terceros (lista fija en el controlador, con su botón «Licencias»), direcciones del proyecto y del código, «Buscar actualizaciones», resultado, número, fecha y novedades desplazables; registrar la vista en `crates/tolocha-ui/ui/app.slint` y la entrada en Ajustes (depende de T004, T009, T010)
- [X] T013 [US6] Conectar la comprobación en un hilo en `crates/tolocha-app/src/app/about.rs` y `crates/tolocha-app/src/app/mod.rs`, con la fila «Avisar de versiones nuevas» de Ajustes, la comprobación al arrancar (una al día, después de mostrar los canales) y el aviso con `crates/tolocha-ui/src/controllers/notifications.rs` (depende de T008, T011, T012)

**Checkpoint**: la página informa de los tres resultados en menos de 10 s y no conecta por sí sola.

---

## Phase 4: User Story 7 - Obtener la versión nueva (Priority: P2)

**Goal**: En Android, descargar e instalar el APK; en Linux y Windows, abrir la página de la versión.

**Independent Test**: Con una versión anterior, actualizar móvil y caja desde la página conservando los
datos; en Linux y Windows, el enlace abre la versión nueva (quickstart.md, bloque C, pasos 4 a 6). Depende de US6.

### Tests (escribir primero, deben fallar)

- [X] T014 [P] [US7] Añadir en `crates/tolocha-net/tests/fetch.rs` la descarga de un archivo grande sin límite total y con 20 s por lectura (R-54), sin cambiar el de las listas
- [X] T015 [P] [US7] Añadir en `crates/tolocha-ui/tests/about.rs`, con dobles de `UpdateInstaller` y `Links`: «Actualizar» o «Ver la versión» según `support()`, sin permiso, avance y cancelación, corte, sin espacio (doble del tamaño de `data-model.md` `Apk.size`), `Invalid`, `OtherSignature`, `Rejected`, versión sin APK y sin navegador (dirección visible)

### Implementación

- [X] T016 [US7] Definir los traits `UpdateInstaller` y `Links` en `crates/tolocha-core/src/ports.rs` y sus dobles en `crates/tolocha-core/src/testing.rs` (contracts/core-services.md, bloque C)
- [X] T017 [US7] Añadir los tiempos de descarga de archivos grandes en `crates/tolocha-net/src/lib.rs` (depende de T014)
- [X] T018 [P] [US7] Implementar `Links` con `webbrowser` 1.2 en `crates/tolocha-app/src/platform/linux.rs` y `crates/tolocha-app/src/platform/windows.rs` (soporte `Link`), declarando la dependencia en `Cargo.toml` y `crates/tolocha-app/Cargo.toml` (R-56) (depende de T016)
- [X] T019 [US7] En `platform/android/app/src/main/java/io/github/izquierdojl/tolochaiptv/TolochaActivity.kt` y `platform/android/app/src/main/AndroidManifest.xml`: `REQUEST_INSTALL_PACKAGES`, `canRequestPackageInstalls`, apertura del ajuste con su alternativa, comprobación de tamaño, SHA-256, paquete, firma y `versionCode`, sesión de `PackageInstaller`, `STATUS_PENDING_USER_ACTION` y `ACTION_VIEW` para enlaces (R-54, R-56)
- [X] T020 [US7] Implementar `UpdateInstaller` y `Links` por JNI en `crates/tolocha-app/src/platform/android.rs` y exponerlos en `crates/tolocha-app/src/platform/mod.rs` (depende de T016, T019)
- [X] T021 [US7] Añadir a `crates/tolocha-ui/src/controllers/about.rs` y `crates/tolocha-ui/ui/views/about.slint` los estados `Descargando` y `Verificando` (diagrama de `data-model.md`), tamaño, avance, «Cancelar», explicación del permiso y mensajes de fallo con enlace a la página (depende de T015, T016)
- [X] T022 [US7] En `crates/tolocha-app/src/app/about.rs`: descarga a `updates/update.apk` de la caché, cancelación, comprobación de espacio, entrega al instalador y borrado del archivo al entregarlo, al cancelar, al fallar y al arrancar (FR-041) (depende de T017, T018, T020, T021)
- [X] T023 [US7] Actualizar `docs/uso.md`, `docs/android.md`, `README.md` (privacidad: la consulta a GitHub) y `CHANGELOG.md` en `[Unreleased]` (FR-043)
- [ ] T024 [US7] **(usuario)** Ensayar la actualización con dos APK firmados con la misma clave y `scripts/release-server.py`, y ejecutar quickstart.md, "Bloque C", anotando en `specs/005-epg-sync-about/validation.md` (depende de T022)
- [ ] T025 [US7] **(usuario)** Decidir sobre la verificación de desarrolladores de Google antes de 2027 y registrar la decisión en `specs/005-epg-sync-about/validation.md` (R-55)

**Checkpoint**: bloque C terminado y validado.

---

# Bloque A: guía de programación

## Phase 5: User Story 1 - Saber qué echan ahora y después (Priority: P1) MVP de la guía

**Goal**: Guía descargada, guardada y asociada; programa actual en las listas y actual y siguiente en el panel.

**Independent Test**: Con una lista y una guía de horarios conocidos, comprobar actual y siguiente en listas y
panel y que cambian solos (quickstart.md, bloque A, pasos 1 a 3, 7 y 9).

Incluye la base que usan US2 y US3.

### Tests (escribir primero, deben fallar)

- [X] T026 [P] [US1] Crear `scripts/make-guide.py` (solo biblioteca estándar): `--channels`, `--days`, `--gzip`, `--edge` y `--out`, con la lista M3U que le corresponde (quickstart.md, "Bloque A")
- [X] T027 [P] [US1] Escribir `crates/tolocha-core/tests/xmltv.rs` según contracts/guide-xmltv.md (elementos, idioma, fechas, tolerancia, `NotAGuide`, `TooLarge`, límites de R-57, entidades externas) y las reglas al construir de `data-model.md` para `programmes.stop`, `programmes.start` y la ventana de −24 h a +7 días; propiedades: ninguna entrada provoca pánico
- [X] T028 [P] [US1] Escribir `crates/tolocha-core/tests/guide_matching.rs` (R-59: exacto, sin mayúsculas, nombre normalizado único; `data-model.md` `links.match_kind`, `links.match_value`) y `crates/tolocha-core/tests/schedule.rs` (actual, hueco, solape, `NowNext`, ventanas de 15 s, `GuideScheduler`: una al día y tres intentos, `data-model.md` `playlists.guide_attempts`, `playlists.guide_success_at`, `playlists.guide_attempted_at`; el contador sobrevive a un reinicio y vuelve a cero con un éxito o a las 24 h; `ask` y `off` nunca se renuevan)
- [X] T029 [P] [US1] Ampliar `crates/tolocha-core/tests/m3u.rs` (`x-tvg-url` y `url-tvg`, la primera de varias, solo `http`/`https`) y `crates/tolocha-core/tests/library_manage.rs` (`data-model.md` `playlists.guide_mode`: `ask`, `auto`, `custom`, `off` y sus transiciones; sin conexión en `ask` y `off`; `load_guide` que falla solo anota `data-model.md` `playlists.guide_outcome`)
- [X] T030 [P] [US1] Ampliar `crates/tolocha-store/tests/secrets.rs`, `crates/tolocha-store/tests/db.rs` y `crates/tolocha-store/tests/playlists.rs`: `SecretId` con los nombres actuales, copia `tolocha.sqlite.before-0.5.0` hecha antes de la 0004 y borrada a los 30 días, migración 0004 desde 0003 (listas existentes en `ask`, `playlists.guide_attempted_at` incluido) y direcciones con credenciales nunca en `data-model.md` `playlists.guide_url` ni `playlists.guide_declared_url` (`playlists.guide_has_secret`, `playlists.guide_declared_has_secret`, `playlists.guide_redacted`, `playlists.guide_declared_redacted`)
- [X] T031 [P] [US1] Escribir `crates/tolocha-store/tests/guide.rs`: construir desde XML plano y gzip, rechazo de XZ y ZIP, sustitución atómica, fallo que conserva la anterior, archivo de otra versión borrado (`data-model.md` `meta.version`, `meta.built_at`), clave `data-model.md` `programmes.(n, start)` y `guide_channels.n`, `NoMatch`, `NoSpace`, `TooLarge` solo con lo guardado tras filtrar (una guía de tres semanas se acepta) y borrado con la lista
- [X] T032 [P] [US1] Escribir `crates/tolocha-ui/tests/guide_now.rs`: filas y panel con y sin programación, avance, siguiente, guía caducada, retroceso en directo (hora menos `Timeshift`), vídeos sin guía, formulario de la lista con los tres modos y «Usar la guía de la lista» marcada al añadir, ofrecimiento único en listas anteriores («Activar guía», «Ahora no») y aviso de «Actualizar ahora» en las que nunca se actualizan
- [X] T033 [P] [US1] Ampliar `crates/tolocha-app/tests/privacy.rs`, `crates/tolocha-app/tests/offline.rs` y `crates/tolocha-app/tests/no_unsolicited_network.rs`: credenciales de guía fuera de registros, guía guardada sin red y ninguna descarga con la guía desactivada o sin decidir

### Implementación

- [X] T034 [US1] Sustituir `PlaylistId` por `SecretId` (`Playlist`, `Guide`, `DeclaredGuide`, `Identity`) en `SecretStore` en `crates/tolocha-core/src/ports.rs`, `crates/tolocha-core/src/testing.rs`, `crates/tolocha-core/src/library.rs` y `crates/tolocha-store/src/secrets.rs`; borrar una lista borra los tres suyos (depende de T030)
- [X] T035 [US1] Crear `crates/tolocha-store/src/migrations/0004_guide.sql` con `data-model.md` `playlists.guide_mode`, `playlists.guide_url`, `playlists.guide_redacted`, `playlists.guide_has_secret`, `playlists.guide_declared_url`, `playlists.guide_declared_redacted`, `playlists.guide_declared_has_secret`, `playlists.guide_success_at`, `playlists.guide_outcome`, `playlists.guide_attempted_at` y `playlists.guide_attempts`; aplicarla en `crates/tolocha-store/src/db.rs`, precedida de la copia `tolocha.sqlite.before-0.5.0`, y llevar los campos a `crates/tolocha-store/src/store.rs` y a `StoredPlaylist` en `crates/tolocha-core/src/ports.rs` (depende de T034)
- [X] T036 [P] [US1] Implementar el lector por eventos en `crates/tolocha-core/src/guide/mod.rs` y `crates/tolocha-core/src/guide/xmltv.rs` con `quick-xml` y las reglas al construir de `data-model.md` `programmes.start`, `programmes.stop`, `programmes.title`, `programmes.descr`, `programmes.season` y `programmes.episode`, declarado en `Cargo.toml` y `crates/tolocha-core/Cargo.toml` (depende de T027)
- [X] T037 [US1] Implementar `crates/tolocha-core/src/guide/matching.rs` y `crates/tolocha-core/src/guide/schedule.rs` (`data-model.md` `links.match_kind`, `links.match_value`, `NowNext.current`, `NowNext.next`, reglas al leer, y `GuideScheduler` con `playlists.guide_success_at`, `playlists.guide_attempted_at` y `playlists.guide_attempts`) (depende de T028, T036)
- [X] T038 [P] [US1] Leer la dirección declarada en `crates/tolocha-core/src/m3u.rs`, sin cambiar el formato de la instantánea (R-60) (depende de T029)
- [X] T039 [US1] Definir `GuideStore` en `crates/tolocha-core/src/ports.rs` e implementarlo en `crates/tolocha-store/src/guide.rs` (`guides/<id>.sqlite`, gzip por sus primeros bytes con `flate2`, solo los canales de la lista, límite de programas tras filtrar, `replace`, `now_next`, `remove`; tablas `data-model.md` `meta.version`, `meta.built_at`, `guide_channels.n`, `guide_channels.guide_id`, `links.*` y `programmes.(n, start)`; R-57, R-58) (depende de T031, T035, T037)
- [X] T040 [US1] En `crates/tolocha-core/src/library.rs`: guardar la dirección declarada en `load`, releer una vez las listas de archivo al estrenar la versión y añadir `load_guide(id, cancel)` con el User-Agent y Referer de la lista (depende de T038, T039)
- [X] T041 [US1] Crear `crates/tolocha-app/src/guide_worker.rs` (hilo único dueño del archivo, que cierra antes de sustituir; rehace `NowNext` al terminar programas) y `crates/tolocha-app/src/app/guide.rs` (planificador al arrancar, al cambiar de lista, cada 15 minutos y con «Actualizar ahora») (depende de T040, T033)
- [X] T042 [US1] Mostrar programa actual y avance en `crates/tolocha-ui/ui/components/channel_row.slint`, `crates/tolocha-ui/src/models.rs` y `crates/tolocha-ui/src/present.rs` (principal, búsqueda, favoritos, recientes y lista lateral), con `chrono` para la hora local (FR-009, FR-016) (depende de T032, T037)
- [X] T043 [US1] Mostrar actual y siguiente en el panel: `crates/tolocha-ui/ui/components/info_overlay.slint`, `crates/tolocha-ui/ui/components/info_types.slint` y `crates/tolocha-ui/src/controllers/player.rs` (FR-010, FR-017) (depende de T042)
- [X] T044 [US1] Guía de la lista (declarada, propia o desactivada, con la dirección enmascarada, y la opción marcada al añadir) en `crates/tolocha-ui/src/controllers/playlist_form.rs` y `crates/tolocha-ui/ui/views/playlist_form.slint`, motivo del fallo y aviso de «Actualizar ahora» en `crates/tolocha-ui/ui/views/playlists.slint`, ofrecimiento único al detectar una guía en `crates/tolocha-app/src/app/guide.rs` y fila «Guía de la lista» en Ajustes (FR-001, FR-006) (depende de T035, T041)

**Checkpoint**: quickstart.md, bloque A, pasos 1 a 3 correctos; 95 % de asociación (SC-002).

---

## Phase 6: User Story 2 - Consultar la programación de un canal (Priority: P2)

**Goal**: Programación por días de un canal y ficha de cada programa, sin detener el vídeo.

**Independent Test**: Abrirla desde la lista y desde la reproducción, pasar al día siguiente y abrir una
ficha, con cada forma de entrada (quickstart.md, bloque A, paso 4). Depende de US1.

### Tests (escribir primero, deben fallar)

- [X] T045 [P] [US2] Añadir en `crates/tolocha-store/tests/guide.rs` las pruebas de `day` y `programme`, con cambio de hora
- [X] T046 [P] [US2] Escribir `crates/tolocha-ui/tests/channel_guide.rs` y ampliar `crates/tolocha-ui/tests/context_menu.rs` e `crates/tolocha-ui/tests/input_map.rs`: «Programación», foco en el actual, teclas de contracts/input-actions.md, huecos, ficha y vuelta; ampliar `crates/tolocha-ui/tests/action_parity.rs` con la programación y la ficha

### Implementación

- [X] T047 [US2] Implementar `day` y `programme` en `crates/tolocha-store/src/guide.rs` y sus peticiones en `crates/tolocha-app/src/guide_worker.rs` (depende de T045)
- [X] T048 [US2] Crear `crates/tolocha-ui/src/controllers/guide.rs` y `crates/tolocha-ui/ui/views/channel_guide.slint` (días, programas y ficha con los datos que traiga la guía) (depende de T046)
- [X] T049 [US2] Añadir «Programación» al menú contextual y el botón de la información en `crates/tolocha-ui/src/controllers/context_menu.rs`, `crates/tolocha-ui/src/controllers/player.rs` y `crates/tolocha-ui/ui/views/player.slint`, y conectar en `crates/tolocha-app/src/app/guide.rs` (depende de T047, T048)

**Checkpoint**: la programación se abre en menos de 500 ms y el vídeo sigue.

---

## Phase 7: User Story 3 - Ver la parrilla de varios canales (Priority: P3)

**Goal**: Parrilla de la carpeta actual, con salto a «Ahora», cambio de carpeta y paso al canal.

**Independent Test**: Abrirla, avanzar tres horas, volver a «Ahora», cambiar de carpeta y reproducir un canal,
con cada forma de entrada (quickstart.md, bloque A, paso 5). Depende de US1; reutiliza la ficha de US2.

### Tests (escribir primero, deben fallar)

- [X] T050 [P] [US3] Añadir en `crates/tolocha-store/tests/guide.rs` las pruebas de `grid` (500 canales, 24 h)
- [X] T051 [P] [US3] Escribir `crates/tolocha-ui/tests/guide_grid.rs` y ampliar `crates/tolocha-ui/tests/input_map.rs`: `G`, `KEYCODE_GUIDE`, hora de referencia, huecos, canal sin guía, «Ahora», carpeta sin grupos ocultos, solo celdas visibles y activar en emisión o fuera; ampliar `crates/tolocha-ui/tests/action_parity.rs` con la parrilla

### Implementación

- [X] T052 [US3] Implementar `grid` en `crates/tolocha-store/src/guide.rs` y su petición en `crates/tolocha-app/src/guide_worker.rs` (depende de T050)
- [X] T053 [US3] Crear `crates/tolocha-ui/ui/views/guide_grid.slint` y `crates/tolocha-ui/ui/components/programme_cell.slint`, con la marca del momento y el actual distinguidos sin depender del color (FR-017), añadiendo sus tokens a `crates/tolocha-ui/ui/theme.slint` y `docs/identidad-visual.md`
- [X] T054 [US3] Ampliar `crates/tolocha-ui/src/controllers/guide.rs` con la parrilla: celdas ya colocadas, solo visibles más un margen, desplazamiento, carpeta y título y horario del enfocado (R-62) (depende de T051, T053)
- [X] T055 [US3] Añadir `G` y la tecla Guía en `crates/tolocha-ui/src/input.rs` y `crates/tolocha-app/src/platform/remote_keys.rs`, el botón «Guía» en `crates/tolocha-ui/ui/components/top_bar.slint` y en el panel de `crates/tolocha-ui/ui/views/player.slint`, y conectar en `crates/tolocha-app/src/app/guide.rs` (depende de T052, T054)
- [X] T056 [P] [US3] Añadir `fuzz/fuzz_targets/parse_xmltv.rs` y su `[[bin]]` en `fuzz/Cargo.toml`
- [X] T057 [US3] Actualizar `docs/uso.md` (guía, teclas, activación y qué hacer en listas que nunca se actualizan), `README.md` (privacidad) y `CHANGELOG.md` en `[Unreleased]` (FR-043)
- [X] T058 [US3] Medir en PC `--bench-startup`, `--bench-zap` y `--mem` con la guía cargada frente a T001 (no empeorar más del 10 %) y anotar en `specs/005-epg-sync-about/validation.md`
- [ ] T059 [US3] **(usuario)** Ejecutar `specs/005-epg-sync-about/quickstart.md`, "Bloque A", en la caja, el móvil y Windows, incluida la carga de la guía grande (SC-003, SC-005) (depende de T055)

**Checkpoint**: bloque A terminado y validado.

---

# Bloques D y B: copia de seguridad y datos compartidos

## Phase 8: User Story 8 - Guardar una copia y llevarla a otro equipo (Priority: P2)

**Goal**: Exportar e importar un archivo cifrado, con «Combinar» o «Sustituir».

**Independent Test**: Exportar en Linux, importar en un Android recién instalado y en otro con datos, y
comparar (quickstart.md, bloques B y D, pasos 11 a 15).

Incluye las marcas y la combinación, que usan US4 y US5.

### Riesgo previo

- [ ] T060 [US8] **(usuario)** Cuanto antes y, como tarde, antes de T084 (no bloquea la copia de seguridad), prueba de descubrimiento (anuncio UDP multicast 239.255.84.76:47853) entre un PC por cable, un móvil y la caja por wifi, con un programa desechable fuera del repositorio y del que Claude prepara el código; anotar en `specs/005-epg-sync-about/validation.md` si basta la biblioteca estándar o hace falta `mdns-sd`, y en ese caso actualizar R-67 y plan.md antes de T084 (R-67)

### Tests (escribir primero, deben fallar)

- [X] T061 [P] [US8] Escribir `crates/tolocha-core/tests/sync_clock.rs`: `data-model.md` `Stamp.ms`, `Stamp.counter`, `Stamp.device`, orden, reloj atrasado y recepción
- [X] T062 [P] [US8] Escribir `crates/tolocha-core/tests/sync_merge.rs` con propiedades (conmutativa, asociativa, idempotente; cualquier orden da lo mismo) y las cuatro reglas de `data-model.md` "Combinar", cada clase de "Elementos", `data-model.md` `playlists.uid`, `playlists.horizon` y `member`, y la unión de listas por dirección o contenido; todos los casos de la tabla "Al unirse" (`join_merge`), incluido dejar el grupo, borrar y volver, y la recuperación de una lista borrada con otro `uid`
- [X] T063 [P] [US8] Ampliar `crates/tolocha-store/tests/db.rs` y escribir `crates/tolocha-store/tests/changes.rs`: migración 0005 desde 0004 con datos, marcas iniciales, `data-model.md` `sync_items.list_uid` a cero para `member`, marca en la misma transacción en cada método que escribe, `data-model.md` `sync_items.(list_uid, kind, key)`, `sync_items.seq`, `sync_items.deleted`, `sync_peers.sent_seq`, y límites de 50 y 2.000 que no son borrados
- [X] T064 [P] [US8] Escribir `crates/tolocha-store/tests/backup.rs` según contracts/backup-format.md: ida y vuelta, contraseña de 8 caracteres y NFC, `NotABackup`, `NewerFormat`, `WrongPasswordOrDamaged`, límites de Argon2 y tamaño, truncado, «Combinar» y «Sustituir» (`data-model.md` `Backup.format`, `Backup.lists`, `Backup.settings`, sin miembros ni identidad), trozos cortados, repetidos o desordenados, listas de más de 64 MB sin contenido, `TooLarge` por encima de 1 GB, memoria acotada, lista borrada que vuelve con otro `uid`, 20 importaciones interrumpidas o dañadas sin cambios (SC-015), todo o nada, credenciales borradas si falla y archivo sin direcciones legibles; guardar el ejemplo del formato 1 en `crates/tolocha-store/tests/fixtures/backup-v1.tolocha` (FR-051)
- [X] T065 [P] [US8] Escribir `crates/tolocha-ui/tests/backup.rs`: contraseña dos veces, aviso de no recuperación, resumen antes de importar (FR-047), «Combinar» por defecto, «Sustituir» con foco en «Cancelar», aviso de grupo, aviso de parar la reproducción, lista de más de 64 MB indicada, `TooLarge` y `NoPicker`; ampliar `crates/tolocha-ui/tests/action_parity.rs` con exportar e importar
- [X] T066 [P] [US8] Añadir en `crates/tolocha-app/tests/privacy.rs` que ni contraseña ni direcciones aparecen en registros ni mensajes al exportar e importar

### Implementación

- [X] T067 [US8] Implementar `crates/tolocha-core/src/sync/{mod,clock,item}.rs` (`data-model.md` `Stamp.ms`, `Stamp.counter`, `Stamp.device` y las clases de "Elementos") y exportarlos en `crates/tolocha-core/src/lib.rs` (depende de T061)
- [X] T068 [US8] Implementar `crates/tolocha-core/src/sync/merge.rs`, `merge` y `join_merge`, incluidos el nombre « (2)», `data-model.md` `playlists.horizon`, la adopción de `playlists.uid` y el `uid` nuevo de una lista recuperada (depende de T062, T067)
- [X] T069 [US8] Crear `crates/tolocha-store/src/migrations/0005_sync.sql` y aplicarla en `crates/tolocha-store/src/db.rs` (`data-model.md` `playlists.uid` de 16 bytes aleatorios con `getrandom`, `playlists.origin_device`, `playlists.horizon`, `sync_items.list_uid`, `sync_items.kind`, `sync_items.key`, `sync_items.ms`, `sync_items.n`, `sync_items.device`, `sync_items.deleted`, `sync_items.seq`, `sync_peers.device`, `sync_peers.sent_seq`, `sync_peers.last_contact`, `sync_peers.last_address`) (depende de T063)
- [X] T070 [US8] Definir `ChangeLog` y `Changed` en `crates/tolocha-core/src/ports.rs` (y su doble en `crates/tolocha-core/src/testing.rs`), implementarlos en `crates/tolocha-store/src/changes.rs` y marcar (`data-model.md` `sync_items.ms`, `sync_items.n`, `sync_items.device`, `sync_items.seq`) desde los métodos actuales de `crates/tolocha-store/src/store.rs` sin cambiar sus firmas (depende de T068, T069)
- [X] T071 [US8] Definir `BackupSink` en `crates/tolocha-core/src/ports.rs` y añadir `pick_backup`, `save_backup` y el error `NoPicker` en `crates/tolocha-ui/src/file_picker.rs` y `crates/tolocha-app/src/platform/file_picker_desktop.rs` (R-71)
- [X] T072 [US8] Implementar `export`, `open` y `apply` en `crates/tolocha-store/src/backup.rs` (R-69, R-70; por trozos sobre `BackupSink`; importación en una transacción; `data-model.md` `Backup.format`, `Backup.app_version`, `Backup.created_at`, `Backup.device_name`, `Backup.settings`, `Backup.lists`), declarando `argon2`, `chacha20poly1305`, `getrandom` y `flate2` en `Cargo.toml` y `crates/tolocha-store/Cargo.toml`, tras comprobar y anotar en research.md el estado de mantenimiento y auditoría (depende de T064, T070, T071)
- [X] T073 [US8] Limpiar al arrancar las credenciales sin lista en `crates/tolocha-app/src/app/backup.rs` (R-70) (depende de T072)
- [X] T074 [US8] Implementar `ACTION_OPEN_DOCUMENT` y `ACTION_CREATE_DOCUMENT`, capturando `ActivityNotFoundException`, con el temporal cifrado en la caché privada que se copia al documento y se borra siempre (también el documento, si falla), en `platform/android/app/src/main/java/io/github/izquierdojl/tolochaiptv/TolochaActivity.kt` y `crates/tolocha-app/src/platform/android.rs` (depende de T071)
- [X] T075 [US8] Crear `crates/tolocha-ui/src/controllers/backup.rs` y `crates/tolocha-ui/ui/views/backup.slint`, con la fila «Copia de seguridad» de Ajustes y «ver contraseña» (depende de T065, T071)
- [X] T076 [US8] Conectar en un hilo en `crates/tolocha-app/src/app/backup.rs` y `crates/tolocha-app/src/app/mod.rs`, refrescando listas y ajustes al importar (depende de T072, T066, T073, T074, T075)
- [X] T077 [P] [US8] Añadir `fuzz/fuzz_targets/backup_file.rs` y en `fuzz/Cargo.toml` su `[[bin]]` y la dependencia de `tolocha-store`

> Nota de implementación (T065, T075): la copia solo se abre desde Ajustes o desde la pantalla de bienvenida, y
> en ninguna de las dos hay reproducción en curso, así que no hace falta el aviso de parar la reproducción.

**Checkpoint**: la copia recupera el 100 % de FR-045 (SC-013) y una importación fallida no cambia nada.

---

## Phase 9: User Story 4 - Las mismas listas y favoritos en todos los dispositivos (Priority: P1)

**Goal**: Unir dispositivos con un código e intercambiar los cambios, cifrados, por la red doméstica.

**Independent Test**: Unir un PC y la caja, comprobar que recibe los datos y añadir, reordenar y quitar un
favorito en cada uno (quickstart.md, bloques B y D, pasos 1 a 5 y 7 a 10). Depende de T060 y de US8.

### Tests (escribir primero, deben fallar)

- [X] T078 [P] [US4] Crear el crate `crates/tolocha-sync` (`crates/tolocha-sync/Cargo.toml`, `src/lib.rs`, errores con `thiserror`) y añadirlo a `Cargo.toml`, con `snow` 0.10, `spake2` 0.4 y `serde_json`, tras comprobar y anotar en research.md su mantenimiento y auditoría (R-66)
- [X] T079 [US4] Escribir `crates/tolocha-sync/tests/discovery.rs`, `crates/tolocha-sync/tests/pairing.rs` y `crates/tolocha-sync/tests/channel.rs` según contracts/sync-protocol.md: paquetes no válidos, etiqueta, código de 8 dígitos (10 minutos, 5 intentos, un uso), nada enviado antes de confirmar, `NotAMember`, `Removed`, tramas y límite de 1 MB (depende de T078)
- [X] T080 [US4] Escribir `crates/tolocha-sync/tests/session.rs` con conexiones reales en `127.0.0.1`: rondas y `ack`, listas primero, sin ecos, corte a medias, versión `Incompatible`, clase desconocida conservada, `join_merge` una sola vez, conexiones cruzadas, 5 dispositivos, archivo en trozos binarios (64 MB como máximo, hash comprobado), reintentos 1, 2 y 4 s, y la batería de SC-008 (100 cambios, 3 dispositivos) (depende de T078)
- [X] T081 [P] [US4] Escribir `crates/tolocha-ui/tests/sharing.rs`: confirmación previa (FR-026), mostrar y escribir código solo con números, dispositivos y último contacto, estados «al día», «pendiente» y «con problema», confirmaciones con foco en «Cancelar», avisos de grupo al borrar lista o historial (FR-030) y refresco sin mover el foco ni tocar lo que se edita (FR-033); en `crates/tolocha-ui/tests/playlist_form.rs`, «Copia de <dispositivo>» y «Elegir otro archivo» en una lista recibida; ampliar `crates/tolocha-ui/tests/action_parity.rs` con la pantalla y esa acción
- [X] T082 [P] [US4] Ampliar `crates/tolocha-app/tests/no_unsolicited_network.rs` (con compartir desactivado no se abre ningún puerto ni se envía nada) y `crates/tolocha-app/tests/privacy.rs` (registros sin direcciones, nombres de canales ni claves)
- [X] T083 [P] [US4] Ampliar `crates/tolocha-store/tests/settings.rs` (`data-model.md` `Settings.device_name` con su valor por defecto y `Settings.sharing` falso), `crates/tolocha-core/tests/library_manage.rs` (lista de archivo recibida: copia sin ruta, `playlists.origin_device`, renovación desde el origen, «Actualizar ahora» sin contacto, elegir otro archivo y cambio de origen, más de 64 MB no compartida) y `crates/tolocha-store/tests/playlists.rs` (persistencia de `playlists.origin_device`)

> Nota de implementación (T083): los casos de la lista de archivo recibida se prueban sobre el almacén real, en
> `crates/tolocha-store/tests/changes.rs`, no en `library_manage.rs`. (T084): sin la prueba previa en aparatos reales
> (T060), el paso de anuncios entre cable y wifi queda sin comprobar.

### Implementación

- [X] T084 [US4] Implementar `crates/tolocha-sync/src/discovery.rs` (anuncio UDP, última dirección conocida, `data-model.md` `sync_peers.last_address`) (depende de T060, T079)
- [X] T085 [US4] Implementar `crates/tolocha-sync/src/channel.rs` (Noise `XXpsk3` y `XX`, tramas) (depende de T079)
- [X] T086 [US4] Implementar `crates/tolocha-sync/src/pairing.rs` (SPAKE2, los cinco pasos de "Unión" e identidad en `SecretId::Identity`), con `join_merge` antes del primer intercambio, `data-model.md` `Identity.device`, `Identity.private_key`, `Identity.public_key`, `Identity.group_id`, `Identity.announce_key` y copia de la base de datos antes de la primera unión (depende de T085)
- [X] T087 [US4] Añadir `data-model.md` `Settings.device_name` (por defecto, nombre del equipo o modelo) y `Settings.sharing` en `crates/tolocha-core/src/model.rs` y `crates/tolocha-store/src/store.rs` (depende de T083)
- [X] T088 [US4] Implementar `crates/tolocha-sync/src/session.rs` y la fachada `Sharing` en `crates/tolocha-sync/src/lib.rs` (mensajes, validación, tiempos, `get_file`, `refresh_file`, `remove`, `leave`, `sync_now`, eventos) sobre `ChangeLog`, con `data-model.md` `Settings.device_name` en `hello` y `sync_peers.sent_seq` y `sync_peers.last_contact` (depende de T080, T084, T085, T086, T087)
- [X] T089 [US4] Listas de archivo recibidas (R-68) en `crates/tolocha-core/src/library.rs` y `crates/tolocha-store/src/store.rs`: copia propia sin ruta, `data-model.md` `playlists.origin_device`, renovación desde el origen, «Actualizar ahora» sin contacto y reasignar archivo (FR-024) (depende de T083, T088)
- [X] T090 [US4] Crear `crates/tolocha-ui/ui/components/code_input.slint`, `crates/tolocha-ui/ui/views/sharing.slint` y `crates/tolocha-ui/src/controllers/sharing.rs`, con la fila «Compartir» de Ajustes; «Copia de <dispositivo>» y «Elegir otro archivo» en `crates/tolocha-ui/ui/views/playlists.slint` y `crates/tolocha-ui/src/controllers/playlist_form.rs` (depende de T081, T087)
- [X] T091 [US4] Avisar del alcance a todo el grupo al borrar una lista o el historial en `crates/tolocha-ui/src/controllers/confirm.rs` y sus llamadas en `crates/tolocha-ui/src/controllers/playlists.rs` y `crates/tolocha-ui/src/controllers/settings.rs` (depende de T090)
- [X] T092 [US4] En `crates/tolocha-app/src/app/sharing.rs`: arrancar y parar `Sharing`, aplicar `Changed` refrescando solo lo afectado sin mover el foco, y mantener la reproducción de una lista borrada hasta salir (depende de T088, T087, T089, T090)
- [X] T093 [US4] Android: `CHANGE_WIFI_MULTICAST_STATE` en `platform/android/app/src/main/AndroidManifest.xml`, `MulticastLock` y cierre de la sesión en segundo plano en `TolochaActivity.kt` (en `platform/android/app/src/main/java/io/github/izquierdojl/tolochaiptv/`) y `crates/tolocha-app/src/platform/android.rs`, con `targetSdk` 36 (R-67) (depende de T092)
- [X] T094 [P] [US4] Añadir `fuzz/fuzz_targets/sync_message.rs` y en `fuzz/Cargo.toml` su `[[bin]]` y la dependencia de `tolocha-sync`

**Checkpoint**: unir la caja solo con el mando en menos de 2 minutos; cambios en menos de 30 s (SC-006, SC-007).

---

## Phase 10: User Story 5 - Seguir en otro dispositivo lo que estaba viendo (Priority: P2)

**Goal**: Posiciones, «Visto», historial y pistas pasan de un dispositivo a otro.

**Independent Test**: Ver un vídeo hasta un punto conocido en un dispositivo y abrirlo en otro (quickstart.md,
bloques B y D, paso 6). Depende de US4.

### Tests (escribir primero, deben fallar)

- [X] T095 [P] [US5] Añadir en `crates/tolocha-sync/tests/session.rs` progreso, «Visto», historial, `history_clear` y pistas entre dos dispositivos
- [X] T096 [P] [US5] Añadir en `crates/tolocha-ui/tests/player.rs` y `crates/tolocha-ui/tests/browse.rs`: un cambio recibido no salta ni interrumpe la reproducción, actualiza filas y «Vistos recientemente», y al abrir el vídeo continúa en la posición recibida

### Implementación

- [X] T097 [US5] Aplicar `Changed` de progreso, historial y pistas a los mapas en memoria en `crates/tolocha-app/src/app/progress.rs`, `crates/tolocha-app/src/app/personal.rs` y `crates/tolocha-app/src/app/sharing.rs`, sin pisar el vídeo en curso (depende de T095, T096)
- [X] T098 [US5] Enviar al momento la posición guardada al salir, pausar o pasar a segundo plano en `crates/tolocha-app/src/app/player.rs` (en Android, antes de cerrar la sesión) (depende de T097)

> Nota de implementación (T095, T096): el recorrido de progreso, historial y pistas se prueba sobre los almacenes reales
> en `crates/tolocha-app/tests/sharing.rs`, no en `session.rs`. El controlador del reproductor no recibe cambios ajenos
> (solo se releen los mapas), así que la prueba de interfaz está en `browse.rs`.

**Checkpoint**: una película continúa en otro dispositivo donde se dejó.

---

## Phase 11: Polish y cierre

- [X] T099 [P] Actualizar `docs/uso.md`, `docs/android.md` (permisos) y `README.md` (compartir, copia, conexiones, privacidad y cortafuegos) y repasar `CHANGELOG.md` en `[Unreleased]` como un solo texto para la 0.5.0 (FR-043)
- [X] T100 Medir en PC `--bench-startup`, `--bench-zap` y `--mem` frente a T001 y la cobertura de `tolocha-core` y `tolocha-store` (≥ 85 %), y anotar en `specs/005-epg-sync-about/validation.md`
- [X] T101 Ejecutar los nuevos destinos de fuzz en local y, **solo si el usuario lo autoriza**, añadirlos a `.github/workflows/fuzz.yml`
  > Nota (T101): ejecutados 90 s cada uno con la cobertura del compilador estable, sin AddressSanitizer (no hay
  > `nightly`): sin fallos. Autorizado por el usuario el 2026-12-23: los cuatro destinos
  > están en `.github/workflows/fuzz.yml`, con el mismo tiempo total que antes.
  > Nota (revisión final): corregidos 12 defectos hallados al revisar el código, cada uno con su prueba salvo el
  > receptor del instalador de Android, el orden de guardado del secreto y el modo «Sustituir» en la interfaz. Se
  > añadió «Unir a mis equipos» a la bienvenida: sin una lista previa no se llegaba a Ajustes y SC-006 no se cumplía.
- [ ] T102 **(usuario)** Ejecutar quickstart.md, "Bloques B y D", en Linux, Windows, móvil y caja, con las seis combinaciones de copia, las medidas de la caja frente a T002 y la captura de tráfico (SC-009, SC-014, SC-015), anotando en `specs/005-epg-sync-about/validation.md`

---

## Phase 12: Correcciones tras probar la 0.5.0 (US9 y US10)

**Goal**: un vídeo a medias se abre siempre, sus marcas se quitan con facilidad y los dispositivos no se descuadran.

### Pruebas primero

- [X] T103 [P] [US9] Pruebas del plazo de apertura: 60 s en vídeo, 10 s en directo, reconexión y salto lento sin gastar reintentos, y «Desde el principio» durante la espera, en `crates/tolocha-core/tests/playback.rs` (FR-052 a FR-055)
- [X] T104 [P] [US9] Servidor de prueba que tarda en servir una posición avanzada y se detiene si se lee seguido, y pruebas del motor con él, en `crates/tolocha-player/tests/mpv_engine.rs` (SC-016)
- [X] T105 [P] [US9] Pruebas de los botones «Desde el principio» en la espera, en el aviso y en el error, y de quitar la marca, en `crates/tolocha-ui/tests/player.rs` y `crates/tolocha-ui/tests/action_parity.rs` (FR-053, FR-055 a FR-057)
- [X] T106 [P] [US10] Pruebas del cierre con confirmación, del arranque y de una posición antigua que no pisa a la nueva en `crates/tolocha-sync/tests/session.rs` y `crates/tolocha-app/tests/sharing.rs` (FR-058 a FR-061, SC-017)

### Implementación

- [X] T107 [US9] Plazo según el tipo de entrada en `crates/tolocha-core/src/playback.rs`; antes de abrir, un vídeo se reconoce por su progreso o su dirección (FR-052, FR-054) (depende de T103)
- [X] T108 [US9] Ajustar `network-timeout` y los saltos en `crates/tolocha-player/src/mpv/engine.rs` para los vídeos (FR-063), y registrar cuánto tardan la apertura y la primera imagen (depende de T104, T107)
- [X] T109 [US9] «Desde el principio» en la espera, en el aviso y en el error, en `crates/tolocha-ui/src/controllers/player.rs`, `crates/tolocha-ui/ui/views/player.slint` y `crates/tolocha-app/src/app/player.rs` (depende de T105, T107)
- [X] T110 [US9] Quitar la marca con una acción a la vista en las listas, con el botón «⋮» de `crates/tolocha-ui/ui/components/channel_row.slint` y el menú en la búsqueda (`crates/tolocha-ui/src/controllers/search.rs`) (FR-057) (depende de T105)
- [X] T111 [US10] `Sharing::flush(plazo)`, que espera la confirmación, y saber si ya se está al día, en `crates/tolocha-sync/src/sharing.rs` (depende de T106)
- [X] T112 [US10] Usarlo al cerrar, en segundo plano y antes de abrir un vídeo, en lugar de la espera fija de 400 ms, en `crates/tolocha-app/src/app/sharing.rs` y `crates/tolocha-app/src/app/player.rs` (FR-059 a FR-061) (depende de T111)
- [X] T113 [P] [US10] Aviso del cortafuegos en la búsqueda en `crates/tolocha-ui/src/controllers/sharing.rs` y `crates/tolocha-ui/ui/views/sharing.slint` (FR-062)
- [X] T114 [P] Corregir el puerto en `README.md` y `docs/uso.md` (abrirlo en los dos equipos, con las órdenes de `ufw`), describir las opciones nuevas y anotar en `CHANGELOG.md`
- [X] T115 Revisar el código, pasar la batería completa y anotar SC-016 y SC-017 en `specs/005-epg-sync-about/validation.md`
- [X] T116 **(usuario)** Repetir con las películas que fallaban y con dos equipos
- [X] T117 [US2] [US3] Ficha única de programa con sus acciones en `crates/tolocha-ui/src/controllers/card.rs` y `crates/tolocha-ui/ui/components/programme_card.slint`, abierta al activar en la parrilla y en la programación (FR-012, FR-015), con pruebas en `crates/tolocha-ui/tests/card.rs`
- [X] T118 [US1] «Información» durante la reproducción: ficha del programa e «Inf. técnica» en `crates/tolocha-ui/src/controllers/player.rs` y `crates/tolocha-app/src/app/guide.rs` (FR-064)
- [X] T119 Que mpv no pueda avisar a un objeto ya liberado al cerrar durante la reproducción, en `crates/tolocha-player/src/mpv/surface.rs`

**Checkpoint**: se publica como 0.5.1 cuando el usuario lo decida.

---

## Dependencies & Execution Order

### Phase Dependencies

```text
Setup (1) ──► Foundational (2) ──► US6 (3) ──► US7 (4)
                                                  │
                                                  ▼
                                   US1 (5) ──► US2 (6) ──► US3 (7)
                                                             │
                                                             ▼
                          T060 ──► US8 (8) ──► US4 (9) ──► US5 (10) ──► 11 ──► 0.5.0
```

### User Story Dependencies

- US6: solo de la fase 2. US7: de US6.
- US1: solo de la fase 2; va después de US7 por orden de trabajo.
- US2 y US3: de US1. US3 reutiliza la ficha y `controllers/guide.rs` de US2, así que se hace después.
- US8: de US1 (`SecretId`, `guide_mode` y la migración 0004).
- US4: de US8 (marcas y combinación) y de T060. US5: de US4.
- T058, T059, T099, T100 y T102 cierran su bloque y dependen de sus historias.

### Within Each Story

Pruebas en rojo, núcleo, almacén, interfaz y conexión en `tolocha-app`. Las que tocan el mismo archivo
(`ports.rs`, `store/guide.rs`, `controllers/about.rs`, `TolochaActivity.kt`) van en orden.

## Parallel Opportunities

| Historia | En paralelo |
|---|---|
| US6 | T005, T006, T007, T008 y T009 |
| US7 | T014 y T015 |
| US1 | T026 a T032 y T033; T036 y T038 |
| US2 | T045 y T046 |
| US3 | T050 y T051; T056 |
| US8 | T061 a T065 y T066; T077 |
| US4 | T078, T081, T082 y T083; T094 |
| US5 | T095 y T096 |

Ejemplo (US1, pruebas): T027 `tests/xmltv.rs`, T028 `tests/guide_matching.rs` y `tests/schedule.rs`, T029
`tests/m3u.rs`, T030 `tolocha-store/tests/secrets.rs`, T031 `tolocha-store/tests/guide.rs` y T032
`tolocha-ui/tests/guide_now.rs`.

## Implementation Strategy

### MVP

Fases 1 a 3: «Acerca de» con la comprobación. Es el incremento más pequeño que se puede usar; se
completa con US7. De la guía, el MVP es US1.

### Incremental Delivery

US6 → US7 → US1 → US2 → US3 → US8 → US4 → US5, validando en cada checkpoint. La 0.5.0 se publica al
terminar la fase 11 y solo cuando el usuario lo decida
(`docs/ramas-y-versiones.md`).

## Notes

- Commits en inglés según Conventional Commits, sin línea de coautoría; se agrupan y se sube a `dev` solo
  cuando el usuario lo pida.
- Marcar cada tarea al terminarla.
- La primera actualización desde la aplicación será de la 0.5.0 a la siguiente; la 0.5.0 se instala a mano.
