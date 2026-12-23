---

description: "Lista de tareas de la especificación 004: películas y series (archivos de vídeo en línea)"
---

# Tasks: Películas y series: archivos de vídeo en línea

**Input**: Documentos de diseño en `specs/004-video-files/`

**Prerequisites**: [plan.md](./plan.md), [spec.md](./spec.md), [research.md](./research.md),
[data-model.md](./data-model.md), [contracts/](./contracts/), [quickstart.md](./quickstart.md)

**Tests**: OBLIGATORIOS (constitución, principio IV, y plan.md). Se escriben primero y DEBEN fallar
antes de implementar. Lo visual se valida a mano y se anota en `validation.md`.

**Organization**: Tareas agrupadas por historia de usuario. Las que necesitan hardware (caja
Android TV, Windows) las ejecuta el usuario.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Puede ejecutarse en paralelo (archivos distintos, sin dependencias pendientes)
- **[Story]**: Historia de usuario (US1…US4)
- Las rutas son relativas a la raíz del repositorio
- Historias: US1 barra y saltos, US2 guardar y continuar, US3 progreso en las listas, US4 final y
  siguiente vídeo
- Los textos nuevos de cada tarea de interfaz van en los dos idiomas, en
  `crates/tolocha-ui/i18n/{es,en}/LC_MESSAGES/tolocha-ui.po`
- La interfaz usa solo los tokens de `crates/tolocha-ui/ui/theme.slint`
- Los canales en directo conservan el comportamiento de 003 (FR-003): las pruebas existentes no se
  modifican para que pasen, salvo por cambios de firma

---

## Phase 1: Setup (línea base y batería de prueba)

**Purpose**: Medidas previas al cambio y fuentes con las que probar.

- [X] T001 Antes de cambiar código, crear `specs/004-video-files/validation.md` con los pasos de quickstart.md (por dispositivo y forma de entrada) y anotar `--bench-startup`, `--bench-zap` (en directos y en la carpeta de vídeos, FR-014) y `--mem` (lista de 50.000) de una compilación de producción del `dev` actual (depende de T002, T003, que solo tocan `scripts/`)
- [X] T002 [P] Crear `scripts/file-server.py` (solo biblioteca estándar, con opciones de directorio y `--port`): sirve con rangos en `/range/`, sin ellos en `/norange/` con un corte de 10 s en `/cut/` y cortando siempre a la mitad en `/truncated/` y `/truncated-norange/` (quickstart.md, "Preparación")
- [X] T003 [P] Ampliar `scripts/make-battery.sh` con la carpeta `videos` y su grupo en `bateria.m3u`: mkv de 10 min 1080p a 8 Mbit/s con dos pistas de audio y el tiempo impreso, avi, mp4 y HLS terminado de 4 min, mkv y avi sin índice y cinco vídeos de 45 s

---

## Phase 2: Foundational (prerrequisitos bloqueantes)

**Purpose**: Reconocer un vídeo, abrirlo en un punto y distinguir el final de un corte. Es el riesgo
principal y todas las historias dependen de ello.

**CRITICAL**: Ninguna historia empieza hasta completar esta fase.

### Pruebas (escribir primero, deben fallar)

- [X] T004 [P] Escribir `crates/tolocha-core/tests/video.rs` para `looks_like_video(url)` (extensiones y rutas de R-43; `ts` y `m3u8` no cuentan), con una prueba de propiedades que demuestre que ninguna entrada provoca pánico
- [X] T005 [P] Añadir en `crates/tolocha-core/tests/playback.rs` las pruebas de `Media` y de final frente a corte (R-46): faltan ≤ `END_MARGIN` → `Ended`; faltan más → reconexión desde la última posición; un segundo corte sin avanzar 5 s es el intento siguiente, no el final; volver a reproducir no pone los intentos a cero y sí avanzar 5 s o un salto del usuario; tres intentos sin avanzar → `Failed`, o `Ended` si se llegó al 95 %; un archivo que siempre acaba en el mismo punto termina en un número acotado de aperturas; sin posicionamiento → `Failed` con `CannotContinue` y ninguna reconexión; en directo, `Ended` se trata como `StreamLost`; `needs_screen` es falso en `Ended` (FR-018, FR-019, FR-020)
- [X] T006 [P] Añadir en `crates/tolocha-player/tests/mpv_engine.rs`, contra un servidor local con y sin rangos: `Media` antes de `FirstFrame` y una vez por apertura según la tabla de R-43, `Ended { position_ms }`, apertura con `start_ms` (y en 0 sin error si no se puede saltar; más allá del final, el motor reabre una vez desde 0 sin emitir `Ended`, R-47) y los límites de caché de vídeo y de directo de contracts/player-engine.md

### Implementación

- [X] T007 Implementar `Media` (`data-model.md` `Media.duration_ms`, `Media.seekable`), `looks_like_video` y las constantes `STEP`, `QUIET`, `END_GUARD` y `END_MARGIN` en `crates/tolocha-core/src/video.rs`, exportados en `crates/tolocha-core/src/lib.rs` (depende de T004)
- [X] T008 Añadir en `crates/tolocha-core/src/playback.rs` los eventos `Media` y `Ended { position_ms }`, `PlayRequest.start_ms` (`data-model.md` `PlayRequest.start_ms`), `PlaybackState::Ended` (`data-model.md` `PlaybackState.Ended`), `Cut` (`data-model.md` `Cut.position_ms`, `Cut.attempts`), el motivo `CannotContinue`, el hecho `Finished` y las transiciones de final, corte y error (depende de T005, T007)
- [X] T009 Reflejar `start_ms`, `Media` y `Ended` en `crates/tolocha-player/src/fake.rs` y ajustar las construcciones de `PlayRequest` en las pruebas (depende de T008)
- [X] T010 Implementar en `crates/tolocha-player/src/mpv/engine.rs` y `crates/tolocha-player/src/mpv/ffi.rs` la detección de `Media` (R-43), la opción `start` por archivo con su reapertura única (R-47), `Ended` al acabar los datos y el reparto 32 + 16 MiB al reconocer un vídeo, volviendo a 48 + 1 en cada apertura (R-45), sin leer mpv desde el hilo de la interfaz (depende de T006, T008)
- [X] T011 Tratar `PlaybackState::Ended` en `crates/tolocha-ui/src/controllers/player.rs` y `crates/tolocha-app/src/app/player.rs`: sin error ni reconexión, se vuelve a la lista (provisional hasta US4); y el mensaje de `CannotContinue` en `crates/tolocha-ui/ui/views/player.slint` y `crates/tolocha-ui/src/present.rs`: el servidor no permite continuar y «Reintentar» empieza desde el principio (FR-019) (depende de T008)

**Checkpoint**: `cargo test --workspace` y `cargo test -p tolocha-player --features mpv` en verde; un
vídeo que termina no muestra error, un corte continúa en el mismo punto y `/truncated/` acaba en error tras
tres intentos.

---

## Phase 3: User Story 1 - Desplazarse por una película con una barra (Priority: P1) MVP

**Goal**: Barra con posición, duración y parte cargada, y saltos a cualquier punto.

**Independent Test**: Reproducir un mkv y un avi de duración conocida, saltar al 50 %, al 90 % y al
10 % con ratón, teclado y mando, y comprobar que la imagen corresponde al tiempo indicado.

### Tests for User Story 1 (escribir primero, deben fallar)

- [X] T012 [P] [US1] Escribir `crates/tolocha-core/tests/transport.rs` con reloj simulado para `Transport`: paso desde el destino pendiente, límites, pulsación mantenida y sus velocidades (R-49), fuera de la barra salto inmediato con la primera pulsación y en la barra ninguno hasta confirmar, soltar o los `QUIET` (FR-007, R-49), un solo salto por gesto, cancelación del destino y pausa sin límite (`BufferFull` no la termina)
- [X] T013 [P] [US1] Añadir en `crates/tolocha-player/tests/mpv_engine.rs` y `crates/tolocha-player/tests/fake_engine.rs` las pruebas de `seek_to` (exacto, conserva pausa, pistas y silencio; `JumpIgnored` sin rangos y fuera de lo cargado), `Buffer` tras cada salto, `Buffering` si tarda más de 500 ms y cambio de audio sin perder la posición (R-48)
- [X] T014 [P] [US1] Añadir en `crates/tolocha-ui/tests/input_map.rs` los contextos `Video` y `Bar` y la tecla `Inicio` según contracts/input-actions.md
- [X] T015 [P] [US1] Añadir en `crates/tolocha-ui/tests/player.rs`: `↑`/`↓` abren el panel con foco en la barra sin cambiar de entrada, rueda sin efecto, Enter/OK con foco en la pausa, navegación entre barra y filas, Atrás cancela la marca antes de cerrar, el panel no se oculta con una marca pendiente, indicador de posición tras cada salto y nada de esto en directo (FR-006 a FR-009, FR-033)

- [X] T016 [P] [US1] Añadir en `crates/tolocha-core/tests/playback.rs` las pruebas de la sesión con `Transport`: `step`, `release`, `seek_to`, salto pendiente en `tick` y `next_deadline`, pausa sin límite, saltos ignorados sin rangos y `Timeshift` intacto en directo (FR-003, FR-005, FR-011)

### Implementation for User Story 1

- [X] T017 [US1] Implementar `Transport` en `crates/tolocha-core/src/video.rs` (`data-model.md` `Transport.position_ms`, `Transport.duration_ms`, `Transport.seekable`, `Transport.loaded`, `Transport.target_ms`, `Transport.gesture`) (depende de T012)
- [X] T018 [US1] Usar `Transport` en `crates/tolocha-core/src/playback.rs` mientras `Media` es `Video`: `step`, `release`, `seek_to`, el comando de salto absoluto, `tick` y `next_deadline` (depende de T016, T017)
- [X] T019 [US1] Añadir `seek_to` a `crates/tolocha-player/src/lib.rs`, `crates/tolocha-player/src/fake.rs` y `crates/tolocha-player/src/mpv/engine.rs` (`seek absolute+exact`, R-44), sin `drop-buffers` al cambiar de audio en un vídeo posicionable, y con el tiempo de cada salto en el registro detallado (SC-002) (depende de T013, T018)
- [X] T020 [US1] Implementar los contextos `Video` y `Bar` y `Key` de `Inicio` en `crates/tolocha-ui/src/input.rs`, manteniendo `map_key` como única tabla, y la tecla `Inicio` en `crates/tolocha-app/src/platform/remote_keys.rs` si el mando la envía (depende de T014)
- [X] T021 [US1] Implementar en `crates/tolocha-ui/src/controllers/player.rs` `Player.media` y la capa `Bar` (`data-model.md` `Player.media`, `Player.layer`), con sus efectos de salto, y los botones de 10 s (depende de T015, T018, T020)
- [X] T022 [US1] Crear `crates/tolocha-ui/ui/components/seek_bar.slint` (tiempo transcurrido, lo cargado, marca, duración; pulsar y arrastrar con tiempo de destino; zona táctil ≥ `touch-min`) y colocarlo como fila sobre las dos del panel en `crates/tolocha-ui/ui/views/player.slint` y `crates/tolocha-ui/ui/app.slint` (depende de T021)
- [X] T023 [US1] Formatear tiempos e indicador de salto en `crates/tolocha-ui/src/present.rs` (FR-004, FR-009) (depende de T022)
- [X] T024 [US1] Conectar en `crates/tolocha-app/src/app/player.rs` y `crates/tolocha-app/src/app/mod.rs` los saltos, la pulsación y liberación de la flecha, el temporizador de `next_deadline` y la barra actualizada al menos cada segundo (depende de T019, T023)

**Checkpoint**: US1 funciona y se puede entregar sola; medir `--mem` con 20 saltos (< 250 MB).

---

## Phase 4: User Story 2 - Continuar donde lo dejé (Priority: P1)

**Goal**: Guardar la posición de cada vídeo y continuar solo desde ella.

**Independent Test**: Ver un vídeo hasta un punto conocido, cerrar, abrir y reproducirlo de nuevo;
repetir forzando el cierre.

### Tests for User Story 2 (escribir primero, deben fallar)

- [X] T025 [P] [US2] Escribir `crates/tolocha-core/tests/progress.rs`: las 6 reglas de `ProgressTracker` (incluidos marcar como no visto y borrar el historial a mitad de la reproducción, y que un corte sin recuperar no marca «Visto»), `resume_point` (incluida la diferencia de duración > 2 % y el caso `Live`), las transiciones de estado y el porcentaje mostrado (data-model.md, "Progreso")
- [X] T026 [P] [US2] Escribir `crates/tolocha-store/tests/progress.rs`: la migración 0003 conserva los datos, ida y vuelta de la tabla, cascada al borrar la lista, conservación al actualizarla, tope de 2.000 por `seq`, `delete_progress`, `clear_progress`; que las escrituras vuelven sin esperar con el hilo de la base de datos ocupado, se aplican en orden y `flush` las espera como mucho el tope dado (R-50)
- [X] T027 [P] [US2] Añadir en `crates/tolocha-core/tests/playback.rs` los hechos `Progress`, `Resumed` y `CannotResume`, `restart()`, el guardado al pausar, saltar, cambiar y salir, «Reintentar» desde la última posición y, sin rangos, conservar la posición previa hasta superarla
- [X] T028 [P] [US2] Añadir en `crates/tolocha-ui/tests/player.rs` las pruebas del aviso «Continúa en mm:ss», que dice cómo volver al principio, el de que no se puede continuar, `Inicio` y el botón «Desde el principio» (FR-017)
- [X] T029 [P] [US2] Añadir en `crates/tolocha-ui/tests/context_menu.rs` la opción «Ver desde el principio»: solo en vídeos a medias y tras las de favoritos (FR-017)

### Implementation for User Story 2

- [X] T030 [US2] Implementar `Progress`, `ProgressTracker` y `resume_point` en `crates/tolocha-core/src/progress.rs` (`data-model.md` `Progress.key`, `Progress.position_ms`, `Progress.duration_ms`, `Progress.state`), exportados en `crates/tolocha-core/src/lib.rs` (depende de T025)
- [X] T031 [US2] Añadir `progress`, `save_progress`, `delete_progress`, `clear_progress` y `flush(máximo)` a `Store` en `crates/tolocha-core/src/ports.rs` y `crates/tolocha-core/src/testing.rs`, y el borrado conjunto en `crates/tolocha-core/src/history.rs` (FR-025) (depende de T030)
- [X] T032 [US2] Crear `crates/tolocha-store/src/migrations/0003_video_progress.sql` (`data-model.md` `video_progress.playlist_id`, `video_progress.key`, `video_progress.position_ms`, `video_progress.duration_ms`, `video_progress.state`, `video_progress.seq`) e implementarlo en `crates/tolocha-store/src/db.rs` y `crates/tolocha-store/src/store.rs`: versión 3, envío sin espera junto a `Db::call`, `synchronous=FULL` solo en esa escritura y `flush` con tope (R-50) (depende de T026, T031)
- [X] T033 [US2] Integrar el progreso en `crates/tolocha-core/src/playback.rs`: punto de inicio, hechos, cada 10 s, `restart()`, `stop_tracking()` y regla de servidor sin rangos (FR-015 a FR-017) (depende de T027, T030)
- [X] T034 [US2] Implementar en `crates/tolocha-ui/src/controllers/player.rs`, `crates/tolocha-ui/ui/views/player.slint`, `crates/tolocha-ui/ui/app.slint` y `crates/tolocha-ui/src/present.rs` el aviso «Continúa en mm:ss» con la forma de volver al principio, el de que no se puede continuar, el efecto de `Inicio` y el botón «Desde el principio» (depende de T020, T021, T028, T033)
- [X] T035 [US2] En `crates/tolocha-app/src/app/player.rs` y `crates/tolocha-app/src/app/mod.rs`: leer el progreso de la lista en un hilo de trabajo y recibir el mapa con un mensaje, retener la apertura de una entrada hasta que llegue sin bloquear la interfaz, pasar `start_ms` al reproducir (también desde «Continuar» y el canal de arranque), guardar sin espera lo que llegue en `Progress` y, al cerrar, llamar a `flush` con un tope de 2 s después de que termine el bucle de eventos (R-50) (depende de T032, T034)
- [X] T036 [US2] Guardar sin espera al pasar a segundo plano: aviso desde `platform/android/app/src/main/java/io/github/izquierdojl/tolochaiptv/TolochaActivity.kt` hasta `crates/tolocha-app/src/platform/android.rs`, encolado para el hilo de la interfaz como las teclas y sin esperar en el de Java (depende de T035)
- [X] T037 [US2] Incluir los vídeos en el texto de confirmación de «Borrar historial» (`crates/tolocha-ui/ui/components/confirm_dialog.slint` y sus traducciones) y, en `crates/tolocha-app/src/app/personal.rs`, llamar a `clear_progress`, vaciar el mapa en memoria y dejar de guardar el vídeo en reproducción (FR-025) (depende de T035)
- [X] T038 [US2] Añadir «Ver desde el principio» en `crates/tolocha-ui/src/controllers/context_menu.rs`, `crates/tolocha-ui/src/present.rs` y `crates/tolocha-ui/ui/components/context_menu.slint`, y aplicarla en `crates/tolocha-app/src/app/personal.rs` y `crates/tolocha-app/src/app/player.rs` (FR-017) (depende de T029, T035)

**Checkpoint**: US1 y US2 (las dos P1) completas.

---

## Phase 5: User Story 3 - Ver en la lista qué he visto y cuánto (Priority: P2)

**Goal**: Barra, porcentaje y «Visto» en todas las listas, y marcado a mano.

**Independent Test**: Con tres episodios, ver uno entero y otro a medias y comprobar las filas en
carpeta, búsqueda, favoritos, recientes y lista lateral.

### Tests for User Story 3 (escribir primero, deben fallar)

- [X] T039 [P] [US3] Añadir en `crates/tolocha-ui/tests/context_menu.rs` «Marcar como visto» y «Marcar como no visto»: cuándo aparece cada una, su orden y que no aparecen en canales en directo (FR-022, FR-029, FR-030)
- [X] T040 [P] [US3] Añadir en `crates/tolocha-ui/tests/browse.rs` y `crates/tolocha-ui/tests/search.rs` las filas con porcentaje, «Visto» o sin cambios, actualizadas al salir del vídeo, incluida la lista lateral (FR-021)

### Implementation for User Story 3

- [X] T041 [US3] Añadir las opciones «Marcar como visto» y «Marcar como no visto» en `crates/tolocha-ui/src/controllers/context_menu.rs` y `crates/tolocha-ui/ui/components/context_menu.slint` (depende de T038, T039)
- [X] T042 [US3] Añadir el progreso a las filas en `crates/tolocha-ui/src/models.rs` y `crates/tolocha-ui/src/present.rs`, consultando el mapa solo al dibujarse (R-50) (depende de T040)
- [X] T043 [US3] Dibujar barra, porcentaje y «Visto» (texto además de color) en `crates/tolocha-ui/ui/components/channel_row.slint`, usado en `crates/tolocha-ui/ui/views/browse.slint`, `crates/tolocha-ui/ui/views/search.slint` y `crates/tolocha-ui/ui/components/side_panel.slint` (depende de T042)
- [X] T044 [US3] Aplicar las acciones del menú en `crates/tolocha-app/src/app/personal.rs` y `crates/tolocha-app/src/app/player.rs`: marcar y desmarcar sin conectar ni esperar al almacén, regla 5 con el vídeo en reproducción, recordar en la sesión qué entradas resultaron vídeo y retirar la marca de las que resulten `Live` (depende de T041, T043)

**Checkpoint**: US3 completa sobre US2.

---

## Phase 6: User Story 4 - Llegar al final y pasar al siguiente (Priority: P3)

**Goal**: Pantalla final con cuenta atrás cancelable y encadenado limitado a tres.

**Independent Test**: Con cinco vídeos cortos, probar cada opción y dejar que se encadenen hasta que
se detengan.

### Tests for User Story 4 (escribir primero, deben fallar)

- [X] T045 [P] [US4] Añadir en `crates/tolocha-ui/tests/input_map.rs` el contexto `End` según contracts/input-actions.md
- [X] T046 [P] [US4] Añadir en `crates/tolocha-ui/tests/player.rs`: opciones y foco inicial de `data-model.md` `Player.layer` = `End`, `Player.countdown` de 10 s, cancelación (también con Atrás, con `C` y al pasar a segundo plano), sin cuenta atrás en el último, ante un directo ni tras un error, sin dar la vuelta, `Player.chained` con máximo 3 puesto a cero por cualquier acción o movimiento del ratón (FR-031, FR-032)

### Implementation for User Story 4

- [X] T047 [US4] Implementar el contexto `End` en `crates/tolocha-ui/src/input.rs` (depende de T045)
- [X] T048 [US4] Implementar `End`, `countdown` y `chained` en `crates/tolocha-ui/src/controllers/player.rs` (`data-model.md` `Player.layer`, `Player.countdown`, `Player.chained`), sustituyendo la vuelta provisional de T011 (depende de T021, T046, T047)
- [X] T049 [US4] Crear `crates/tolocha-ui/ui/components/end_panel.slint` y colocarlo en `crates/tolocha-ui/ui/views/player.slint` y `crates/tolocha-ui/ui/app.slint`, con el nombre del siguiente y sus textos en `crates/tolocha-ui/src/present.rs` (depende de T048)
- [X] T050 [US4] En `crates/tolocha-app/src/app/player.rs`: temporizador de 1 s, decidir si el siguiente es vídeo sin conectar (R-51), reproducirlo, «Ver de nuevo» desde 0 mantener la pantalla encendida solo durante la cuenta atrás (FR-020) y cancelarla con el aviso de segundo plano de T036 (depende de T036, T049)

**Checkpoint**: Las cuatro historias funcionan.

---

## Phase 7: Polish y cierre

**Purpose**: Paridad, privacidad, documentación y validación.

- [X] T051 [P] Ampliar `crates/tolocha-ui/tests/action_parity.rs`: barra, pantalla final, «desde el principio» y marcado con ratón, teclado y cruceta (SC-001)
- [X] T052 [P] Ampliar `crates/tolocha-app/tests/privacy.rs` (ni direcciones ni credenciales en `video_progress` ni en los registros, FR-026) y `crates/tolocha-app/tests/no_unsolicited_network.rs` (listas, menú, marcado y cuenta atrás sin conexiones, FR-002, FR-031)
- [X] T053 [P] Ampliar `crates/tolocha-app/examples/seed.rs` para sembrar 2.000 progresos (SC-007)
- [X] T054 [P] Actualizar `docs/uso.md` y `README.md`: barra, reanudación, indicaciones de progreso, tabla de teclas y diferencias entre vídeos y directos (FR-028)
- [X] T055 [P] Anotar en `CHANGELOG.md`, bajo `Unreleased`, las funciones nuevas y el cambio de `↑`/`↓` y la rueda en los vídeos; no subir la versión ni publicar
- [X] T056 [P] Documentar en `docs/identidad-visual.md` la barra, la pantalla final y el progreso en las filas
- [X] T057 Ejecutar las comprobaciones automáticas de quickstart.md, `cargo deny check`, cobertura del núcleo ≥ 85 % y las pruebas del motor también con mpv 0.42.0 (research.md)
- [X] T058 Validar en Linux todos los pasos de quickstart.md con teclado, solo ratón y solo cruceta, y comparar con T001; anotar en `specs/004-video-files/validation.md` (SC-002 a SC-009) (depende de T053)
- [X] T059 Repetir en Android (emulador o caja TV) los pasos 1, 3, 5, 9, 14, 15 y 20 y el paso a segundo plano, también durante una cuenta atrás; anotar en `specs/004-video-files/validation.md` (ejecuta el usuario en la caja) (depende de T058)

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (1)**: sin dependencias; T001 antes de cualquier cambio de código.
- **Foundational (2)**: depende de Setup y BLOQUEA todas las historias.
- **Historias (3 a 6)**: dependen de la fase 2 y, salvo US1, también de otras historias (abajo).
- **Polish (7)**: depende de las historias que se vayan a entregar.

### User Story Dependencies

```text
Fase 2 ──► US1 (P1) ──► US2 (P1) ──► US3 (P2)
                                └──► US4 (P3)
```

- US2 necesita de US1 la tecla `Inicio`, el salto absoluto y `Player.media`.
- US3 usa el almacén, el mapa de progreso y el menú contextual de US2.
- US4 necesita de US1 `Player.media` y de US2 el aviso de paso a segundo plano. No depende de US3.
- Casi todas tocan `controllers/player.rs`, `views/player.slint` y `app/player.rs`: se hacen en
  orden de prioridad, no a la vez.

### Parallel Opportunities

- Setup: T002 y T003.
- Fase 2: las pruebas T004 a T006.
- En cada historia, las pruebas marcadas [P].
- Polish: T051 a T056.

## Parallel Example per User Story

| Historia | En paralelo |
|---|---|
| US1 | T012 (posición), T013 (motor), T014 (teclas), T015 (controlador) y T016 (sesión) |
| US2 | T025 (progreso), T026 (almacén), T027 (sesión), T028 (controlador) y T029 (menú) |
| US3 | T039 (menú) y T040 (filas) |
| US4 | T045 (teclas) y T046 (controlador) |

## Implementation Strategy

### MVP First

1. Fases 1 y 2.
2. Fase 3 (US1) y validarla de forma independiente, incluida la memoria.

En el MVP, al terminar un vídeo se vuelve a la lista; «Ver de nuevo» y «Volver» (FR-018) llegan con
US4.

### Incremental Delivery

US1 → US2 → US3 → US4, validando en cada checkpoint. Corresponde a una versión menor (0.4.0), que se
publica solo cuando el usuario lo decida.

## Notes

- Commits en inglés según Conventional Commits, sin línea de coautoría; se agrupan y se sube a `dev`
  solo cuando el usuario lo pida.
- Marcar cada tarea al terminarla.
