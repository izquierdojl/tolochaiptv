---

description: "Lista de tareas de la especificación 003: controles de reproducción y lista lateral de canales"
---

# Tasks: Controles de reproducción y lista lateral de canales

**Input**: Documentos de diseño en `specs/003-player-controls/`

**Prerequisites**: [plan.md](./plan.md), [spec.md](./spec.md), [research.md](./research.md),
[data-model.md](./data-model.md), [contracts/](./contracts/), [quickstart.md](./quickstart.md)

**Tests**: OBLIGATORIOS (constitución, principio IV, y plan.md). Se escriben primero y DEBEN fallar
antes de implementar. Lo visual se valida a mano y se anota en `validation.md`.

**Organization**: Tareas agrupadas por historia de usuario. Las que necesitan hardware (caja
Android TV, Windows) las ejecuta el usuario.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Puede ejecutarse en paralelo (archivos distintos, sin dependencias pendientes)
- **[Story]**: Historia de usuario (US1…US6)
- Las rutas son relativas a la raíz del repositorio
- Historias: US1 lista lateral, US2 pantalla completa y silencio, US3 búfer y pausa, US4 pista de
  audio, US5 subtítulos, US6 información
- Los textos nuevos de cada tarea de interfaz van en los dos idiomas, en
  `crates/tolocha-ui/i18n/{es,en}/LC_MESSAGES/tolocha-ui.po`
- Cada botón nuevo ocupa su posición de contracts/input-actions.md, sección "Panel", y usa solo
  los tokens de `crates/tolocha-ui/ui/theme.slint`

---

## Phase 1: Setup (línea base y batería de prueba)

**Purpose**: Medidas previas al cambio y fuentes con las que probar.

- [X] T001 Before changing any code, record the baseline in `specs/003-player-controls/validation.md`: create the report skeleton (the 10 steps of quickstart.md, per device and input method) and note `--bench-zap` and `--mem` (50,000-channel list, 1080p 8 Mbit/s, 2 min) of a release build of the current `dev` (quickstart.md steps 7 and 9)
- [X] T002 [P] Create `scripts/live-server.py`, a standard-library HTTP server that serves a given directory's MPEG-TS and live HLS at real-time speed and ignores `Range` requests, with options for directory and port (quickstart.md, "Preparación")
- [X] T003 [P] Extend `scripts/make-battery.sh` with a 1080p ~8 Mbit/s channel with Spanish and English audio in different tones (language metadata set), a channel with text subtitles, a channel with DVB subtitles when the source material allows it (otherwise print how to add one) and a channel without audio; add them to `bateria.m3u` and point the final message at `scripts/live-server.py`

---

## Phase 2: Foundational (prerrequisitos bloqueantes)

**Purpose**: Límite de memoria del búfer, tabla de teclas por contexto, capas del reproductor y panel
de dos filas. Todas las historias dependen de ello.

**CRITICAL**: Ninguna historia empieza hasta completar esta fase.

### Límites del búfer (riesgo principal, R-30)

- [X] T004 Write a failing test in `crates/tolocha-player/tests/mpv_engine.rs` that reads back `cache-secs`, `demuxer-max-bytes`, `demuxer-max-back-bytes` and `demuxer-donate-buffer` from a started engine (contracts/player-engine.md, "Opciones de mpv que cambian")
- [X] T005 Set those options in `crates/tolocha-player/src/mpv/engine.rs`, then measure `--mem` as in T001 and record it in `specs/003-player-controls/validation.md`; if `max_rss_anon_kb` is 250,000 or more, lower `demuxer-max-bytes` to 40 MiB (R-30) (depends on T001, T004)

### Teclas, contextos y capas

- [X] T006 Write failing tests for the whole key table of contracts/input-actions.md in `crates/tolocha-ui/tests/input_map.rs`: new actions `SeekBack`, `SeekForward`, `TogglePause`, `ToggleMute`, `ToggleInfo`, `ToggleSideList`, `OpenAudioMenu`, `OpenSubtitleMenu`; contexts `Panel`, `SideList`, `TrackMenu`; `Key::Pause`; `f` fullscreen and `b` favorite everywhere; `s` Settings only outside the player; text fields still type letters and space
- [X] T007 Implement those actions, contexts and `Key::Pause` (also in `Key::from_slint`) in `crates/tolocha-ui/src/input.rs`, keeping `map_key` as the only key table (R-39) (depends on T006)
- [X] T008 Write failing tests in `crates/tolocha-ui/tests/player.rs` for the layers of `data-model.md` `Player.layer` and `Player.panel_visible`: Enter/OK opens the panel with focus, mouse or automatic display shows it without focus (FR-005), `↑`/`↓` change row only with a focused panel (FR-032) and pick the horizontally closest button, one focused layer at a time (FR-007), Back closes the layer before leaving (FR-006), auto-hide after 4 s drops the focus, and the error panel takes focus only when `layer` is `None`
- [X] T009 Replace the overlay/keypad flags with `Player.layer` and `Player.panel_visible` and the two-row button model (current buttons only; each story adds its own) in `crates/tolocha-ui/src/controllers/player.rs` (depends on T007, T008)
- [X] T010 Draw the panel in two rows, each scrolling horizontally to keep the focused button visible and draggable by touch, in all three form factors, in `crates/tolocha-ui/ui/views/player.slint`, with its properties in `crates/tolocha-ui/ui/app.slint`, tokens in `crates/tolocha-ui/ui/theme.slint` and presentation in `crates/tolocha-ui/src/present.rs` (FR-031) (depends on T009)
- [X] T011 Select the input context from `Player.layer` in `dispatch` and ignore key repeat for letters and Space (arrows keep repeating) in `on_key`, in `crates/tolocha-app/src/app/mod.rs`; adapt `crates/tolocha-app/src/app/player.rs` and add a repeat/text-field case to `crates/tolocha-ui/tests/ui_keys.rs` (depends on T007, T009)
- [X] T012 [P] Add Android `MEDIA_PLAY_PAUSE`, `MEDIA_PLAY` and `MEDIA_PAUSE` to `key_text`, translated to the Pause key, with their tests, in `crates/tolocha-app/src/platform/remote_keys.rs` (R-39) (depends on T007)

**Checkpoint**: `cargo test --workspace` verde; `B` marca favoritos, el panel tiene dos filas y la
memoria está dentro del presupuesto.

---

## Phase 3: User Story 1 - Cambiar de canal sin dejar de ver el vídeo (Priority: P1) 🎯 MVP

**Goal**: Lista lateral superpuesta con carpetas y canales, sin detener el vídeo.

**Independent Test**: Reproducir un canal, abrir la lista lateral, cambiar de carpeta, reproducir tres
canales seguidos y cerrarla, con ratón, teclado y mando.

### Tests for User Story 1 (escribir primero, deben fallar)

- [X] T013 [P] [US1] Add tests for the single-column side mode in `crates/tolocha-ui/tests/browse.rs`: opens on the current folder focused on the playing channel, `←`/Back to folders and `→`/Enter into one, same folders and order as the main view including "Favoritos" and "Vistos recientemente" without hidden groups (FR-023), list refresh keeps the focused channel, no top bar nor "Continuar"
- [X] T014 [P] [US1] Add tests in `crates/tolocha-ui/tests/player.rs` for `Player.layer` = `SideList`: `C` and close toggle it, Back goes channels → folders → closed, `↑`/`↓` do not zap, Channel±/PageUp/PageDown and digits do (FR-025), activating a channel keeps it open and takes the zap list from `Browse` (FR-024, R-38), `C` opens it from the error panel and the error does not take its focus

### Implementation for User Story 1

- [X] T015 [US1] Implement the side mode of `Browse` (one column: folders or channels) in `crates/tolocha-ui/src/controllers/browse.rs` (depends on T013)
- [X] T016 [US1] Implement the `SideList` layer and its effects in `crates/tolocha-ui/src/controllers/player.rs` (depends on T014, T015)
- [X] T017 [US1] Create `crates/tolocha-ui/ui/components/side_panel.slint` drawing the existing `BrowseBridge` models with virtualized rows: semi-transparent, 4.5:1 text contrast, leaves 60 % of the width uncovered on TV and desktop and one third of the screen in compact (FR-022), current channel marked, close and folders buttons (depends on T015)
- [X] T018 [US1] Place the side panel over the video (above the error message, without resizing the video) in `crates/tolocha-ui/ui/views/player.slint` and `crates/tolocha-ui/ui/app.slint`, and add the "Canales" button to row 2 of the panel (depends on T016, T017)
- [X] T019 [US1] Wire it in `crates/tolocha-app/src/app/player.rs` and `crates/tolocha-app/src/app/mod.rs`: open/close, play from the list, `B`, right click, long press and held OK (≥ 600 ms) open the context menu of the focused channel, wheel scrolls the list, and leaving the player returns the main view to the last channel in the folder it was chosen from (FR-026) (depends on T018)

**Checkpoint**: US1 funciona y se puede entregar sola.

---

## Phase 4: User Story 2 - Pantalla completa y silencio (Priority: P1)

**Goal**: `F` pantalla completa, `M` silencio, `B` favorito, también con botones.

**Independent Test**: Con un canal en reproducción, pulsar `F`, `M` y `B` dos veces cada una; la
segunda deshace la primera.

### Tests for User Story 2 (escribir primero, deben fallar)

- [X] T020 [P] [US2] Add tests in `crates/tolocha-ui/tests/player.rs` for `data-model.md` `Player.muted`: toggle from video and panel, notice on activation and on channel change while muted, indicator while the panel is visible (FR-015), initially off (FR-014)
- [X] T021 [P] [US2] Add a test in `crates/tolocha-player/tests/fake_engine.rs` for `set_muted` persisting across `play` calls

### Implementation for User Story 2

- [X] T022 [US2] Add `set_muted` to `PlayerEngine` in `crates/tolocha-player/src/lib.rs`, `crates/tolocha-player/src/fake.rs` and `crates/tolocha-player/src/mpv/engine.rs` (property `mute`, R-36) (depends on T021)
- [X] T023 [US2] Implement the mute effect and state in `crates/tolocha-ui/src/controllers/player.rs` and keep it for the whole application run (never stored) in `crates/tolocha-app/src/app/player.rs` (depends on T020, T022)
- [X] T024 [US2] Add the mute button, the mute indicator and, on desktop only, the fullscreen button in `crates/tolocha-ui/ui/views/player.slint` and `crates/tolocha-ui/ui/app.slint` (depends on T023)
- [X] T025 [US2] Make `F` toggle fullscreen on every desktop screen (also browse, search, settings, playlists, welcome and form without a focused text field), with no effect on Android, keeping `F11` and double click, in `crates/tolocha-app/src/app/mod.rs` and `crates/tolocha-app/src/app/player.rs` (FR-001) (depends on T011)

**Checkpoint**: US1 y US2 (las dos P1) completas.

---

## Phase 5: User Story 3 - Retroceder y pausar unos segundos (Priority: P2)

**Goal**: Saltos de 5 s dentro del búfer en memoria y pausa limitada por él.

**Independent Test**: Con `scripts/live-server.py`, ver un minuto, retroceder hasta el límite, avanzar
hasta el directo, pausar, reanudar y dejar una pausa hasta que se reanude sola.

### Tests for User Story 3 (escribir primero, deben fallar)

- [X] T026 [P] [US3] Write `crates/tolocha-core/tests/timeshift.rs` with a simulated clock covering `data-model.md` `Timeshift.behind`, `Timeshift.paused_at` and `Timeshift.window`: constants `STEP` and `MAX_BEHIND`, both limit formulas, results under 0.5 s not sent, resume adds the paused time, state diagram and resets
- [X] T027 [P] [US3] Add session tests in `crates/tolocha-core/tests/playback.rs`: seek and pause only in `Playing`, `BufferFull` while paused resumes and yields `ResumedByFullBuffer`, channel change and reconnection start live and unpaused, the error path after the buffer runs out reconnects as before
- [X] T028 [P] [US3] Add tests against the local source in `crates/tolocha-player/tests/mpv_engine.rs`: `set_paused`, `seek_by` inside the cache, periodic `Buffer` events, `BufferFull` when paused and full but not at end of stream (R-32), stale events dropped by entry id

### Implementation for User Story 3

- [X] T029 [US3] Implement `Timeshift` in `crates/tolocha-core/src/timeshift.rs` and export it in `crates/tolocha-core/src/lib.rs` (depends on T026)
- [X] T030 [US3] Add the `Buffer` and `BufferFull` events, the pause and seek commands and the `Timeshift` to `Session` in `crates/tolocha-core/src/playback.rs` (depends on T027, T029)
- [X] T031 [US3] Add `set_paused` and `seek_by` to `crates/tolocha-player/src/lib.rs` and `crates/tolocha-player/src/fake.rs` (depends on T030)
- [X] T032 [US3] Implement them in `crates/tolocha-player/src/mpv/engine.rs` (`seek relative+exact`, `pause`, observe `demuxer-cache-idle`, publish `Buffer` every 500 ms without reading mpv from the UI thread) and read the `demuxer-cache-state` node in `crates/tolocha-player/src/mpv/ffi.rs` with `// SAFETY:` comments (depends on T028, T031)
- [X] T033 [US3] Add tests in `crates/tolocha-ui/tests/player.rs` and implement in `crates/tolocha-ui/src/controllers/player.rs`: seek and pause effects, `←`/`→` on the error panel still move between its buttons, the panel does not auto-hide while paused, initial panel focus on pause (depends on T030)
- [X] T034 [US3] Add the back, pause and forward buttons to row 1, the brief distance-to-live indicator with limit and "not available" notices, the pause indicator and the automatic-resume notice in `crates/tolocha-ui/ui/views/player.slint`, `crates/tolocha-ui/ui/app.slint` and `crates/tolocha-ui/src/present.rs` (FR-011, FR-028) (depends on T033)
- [X] T035 [US3] Wire session commands, buffer events and notices in `crates/tolocha-app/src/app/player.rs`; a new channel starts playing even if the previous one was paused (depends on T032, T034)

**Checkpoint**: US3 funciona sola sobre la fase 2.

---

## Phase 6: User Story 4 - Elegir la pista de audio (Priority: P2)

**Goal**: Menú de pistas de audio y elección recordada por canal.

**Independent Test**: Con el canal de dos pistas, cambiar de una a otra, cerrar la aplicación y
comprobar que se recuerda.

### Tests for User Story 4 (escribir primero, deben fallar)

- [X] T036 [P] [US4] Write `crates/tolocha-core/tests/tracks.rs` covering `data-model.md` `Track.id`, `Track.kind`, `Track.ordinal`, `Track.language`, `Track.title`, `Track.selected`, `TrackChoice.audio`, `TrackChoice.subtitles`, `TrackRef.language`, `TrackRef.title`, `TrackRef.ordinal` and the three matching rules in order, with no match leaving the stored choice untouched
- [X] T037 [P] [US4] Write `crates/tolocha-store/tests/tracks.rs`: migration 0002 keeps existing data, `data-model.md` `track_choices.playlist_id`, `track_choices.key`, `track_choices.audio_lang`, `track_choices.audio_title`, `track_choices.audio_ordinal`, `track_choices.sub_mode`, `track_choices.sub_lang`, `track_choices.sub_title`, `track_choices.sub_ordinal` round-trip, cascade delete and survival of a playlist refresh (FR-030)
- [X] T038 [P] [US4] Add tests against a local multi-audio source in `crates/tolocha-player/tests/mpv_engine.rs`: `Tracks` event, remembered audio applied on open as per-file `loadfile` options that do not leak to the next channel, `select_audio` drops the buffer and returns to live without reopening

### Implementation for User Story 4

- [X] T039 [US4] Implement `Track`, `TrackRef`, `TrackChoice` and the matching in `crates/tolocha-core/src/tracks.rs`, exported in `crates/tolocha-core/src/lib.rs` (depends on T036)
- [X] T040 [US4] Add `Store::track_choice` / `set_track_choice` in `crates/tolocha-core/src/ports.rs` and `crates/tolocha-core/src/testing.rs`, create `crates/tolocha-store/src/migrations/0002_track_choices.sql` and implement it in `crates/tolocha-store/src/db.rs` and `crates/tolocha-store/src/store.rs` (depends on T037, T039)
- [X] T041 [US4] Add `PlayRequest.tracks`, the `Tracks` event and the audio selection command to `crates/tolocha-core/src/playback.rs`: reconnections keep the current choice and an audio change resets the timeshift if present; cover it in `crates/tolocha-core/tests/playback.rs` (FR-017) (depends on T039)
- [X] T042 [US4] Add `select_audio` to `crates/tolocha-player/src/lib.rs` and `crates/tolocha-player/src/fake.rs`, and implement in `crates/tolocha-player/src/mpv/engine.rs` and `crates/tolocha-player/src/mpv/ffi.rs` the `track-list` reading, `alang`/`aid` per file, `aid` + `drop-buffers` and `aid=auto` fallback (R-33, R-35) (depends on T038, T041)
- [X] T043 [US4] Add tests in `crates/tolocha-ui/tests/player.rs` and implement `Player.layer` = `TrackMenu` (audio) in `crates/tolocha-ui/src/controllers/player.rs`: `A` toggles, the menu updates when tracks change, Channel± closes it and zaps, messages for a single track and for "Este canal no tiene audio" (FR-016, FR-019) (depends on T041)
- [X] T044 [US4] Create `crates/tolocha-ui/ui/components/track_menu.slint`, place it in `crates/tolocha-ui/ui/views/player.slint`, add the audio button to row 2 and the names (language, title or ordinal) in `crates/tolocha-ui/src/present.rs` and `crates/tolocha-ui/ui/app.slint` (depends on T043)
- [X] T045 [US4] In `crates/tolocha-app/src/app/player.rs` read the choice before playing, check it when `Tracks` arrives and save it only when the user picks in the menu (R-35, FR-029) (depends on T040, T042, T044)

**Checkpoint**: US4 funciona y la elección sobrevive al reinicio.

---

## Phase 7: User Story 5 - Activar los subtítulos (Priority: P2)

**Goal**: Menú de subtítulos con "Desactivados" y elección recordada. Depende de US4 (pistas, menú y
almacén).

**Independent Test**: Activar, cambiar y desactivar subtítulos; repetir en un canal sin ellos.

### Tests for User Story 5 (escribir primero, deben fallar)

- [X] T046 [P] [US5] Add tests in `crates/tolocha-player/tests/mpv_engine.rs`: `sid=no` by default on every channel, `select_subtitles` with and without id, buffer kept, teletext and other undecodable tracks not reported (R-34)
- [X] T047 [P] [US5] Add tests in `crates/tolocha-ui/tests/player.rs`: `S` toggles the menu with "Desactivados" first, active one marked, "Este canal no tiene subtítulos", remembered `TrackChoice.subtitles` (`data-model.md`) applied, including off

### Implementation for User Story 5

- [X] T048 [US5] Add the subtitle selection command to `crates/tolocha-core/src/playback.rs` and `select_subtitles` to `crates/tolocha-player/src/lib.rs`, `crates/tolocha-player/src/fake.rs` and `crates/tolocha-player/src/mpv/engine.rs`, filtering undecodable formats (depends on T046)
- [X] T049 [US5] Implement the subtitle variant of the menu in `crates/tolocha-ui/src/controllers/player.rs`, its button in `crates/tolocha-ui/ui/views/player.slint` and its texts in `crates/tolocha-ui/src/present.rs` (depends on T047)
- [X] T050 [US5] Apply the remembered choice when `Tracks` arrives and save it on selection in `crates/tolocha-app/src/app/player.rs` (depends on T048, T049)
- [ ] T051 [US5] Check DVB subtitles over MPEG-TS on Linux and text-subtitle fonts on the Android emulator; if libass finds no fonts, generate a `fonts.conf` pointing at the system font folder (never `sub-fonts-dir`) in `crates/tolocha-app/src/platform/android.rs`, and record both results in `specs/003-player-controls/validation.md` (R-34) (depends on T050)

**Checkpoint**: US4 y US5 completas.

---

## Phase 8: User Story 6 - Información de la reproducción (Priority: P3)

**Goal**: Datos técnicos sobre el vídeo, actualizados y sin direcciones.

**Independent Test**: Abrir la información en un canal conocido y compararla con `ffprobe`.

### Tests for User Story 6 (escribir primero, deben fallar)

- [X] T052 [P] [US6] Add tests in `crates/tolocha-player/tests/mpv_engine.rs`: `Stats` only while `set_stats(true)`, every 500 ms, with unavailable fields empty
- [X] T053 [P] [US6] Add tests in `crates/tolocha-ui/tests/player.rs`: `data-model.md` `Player.info_visible` is independent of `Player.layer`, not closed by Back, kept on channel change; every `data-model.md` `PlaybackStats` field has a row, missing ones show "No disponible", and no text contains the channel URL or credentials (FR-021, SC-008)

### Implementation for User Story 6

- [X] T054 [US6] Add `PlaybackStats` and the `Stats` event to `crates/tolocha-core/src/playback.rs`, and `set_stats` to `crates/tolocha-player/src/lib.rs` and `crates/tolocha-player/src/fake.rs` (depends on T053)
- [X] T055 [US6] Collect the statistics on the mpv event thread in `crates/tolocha-player/src/mpv/engine.rs`, using `cache-speed` as reception rate (R-37) (depends on T052, T054)
- [X] T056 [US6] Implement the toggle in `crates/tolocha-ui/src/controllers/player.rs`, the overlay and row 2 button in `crates/tolocha-ui/ui/views/player.slint` and `crates/tolocha-ui/ui/app.slint`, and the formatting (channel name, seconds behind and ahead) in `crates/tolocha-ui/src/present.rs` (FR-020) (depends on T054)
- [X] T057 [US6] Call `set_stats` and pass `Stats` to the view in `crates/tolocha-app/src/app/player.rs` (depends on T055, T056)

**Checkpoint**: Las seis historias funcionan.

---

## Phase 8b: Pantalla activa y ratón (ajuste del usuario, 2026-12-22)

- [X] T066 Write failing tests: `needs_screen` in `crates/tolocha-core/tests/playback.rs`, and hiding the pointer in `crates/tolocha-ui/tests/pointer.rs` (FR-033, FR-034)
- [X] T067 Implement `Session::needs_screen` in `crates/tolocha-core/src/playback.rs` and `ScreenAwake` for Linux, Windows and Android in `crates/tolocha-app/src/platform/`, driven from `crates/tolocha-app/src/app/player.rs` (R-41) (depends on T066)
- [X] T068 Hide the idle pointer over the video in `crates/tolocha-ui/ui/app.slint`, `crates/tolocha-ui/ui/views/player.slint` and `crates/tolocha-ui/src/pointer.rs` (R-42) (depends on T066)
- [X] T069 Update `CHANGELOG.md` and `docs/uso.md`
- [X] T070 Redraw `assets/branding/emblem.svg` with a satellite dish, waves and a globe instead of the play symbol, regenerate the icons with `assets/branding/generate.sh` and update `docs/identidad-visual.md`
- [X] T071 [US6] Add the screen, processor and memory of the system to the information: tests and rows in `crates/tolocha-ui/`, reading in `crates/tolocha-app/src/platform/system.rs` (Linux, Android, Windows), and docs (FR-035)

---

## Phase 9: Polish y cierre

**Purpose**: Paridad, privacidad, documentación y validación.

- [X] T058 [P] Extend `crates/tolocha-ui/tests/action_parity.rs` so every new action has keyboard, pointer and D-pad routes (fullscreen excepted on TV) and both panel rows are reachable (SC-001, FR-004)
- [X] T059 [P] Extend `crates/tolocha-app/tests/privacy.rs` so playing, choosing tracks and showing statistics leaves no URL nor credential in logs or database `track_choices` rows
- [X] T060 [P] Update `docs/uso.md` and `README.md` (key table, side list, buffer and pause, tracks, information) (FR-008)
- [X] T061 [P] Add to `CHANGELOG.md` under `Unreleased` the new features and a clear warning that `F` and `S` change meaning; do not bump the version nor publish (FR-008)
- [X] T062 [P] Document the two-row panel, side list, track menu and indicators in `docs/identidad-visual.md`
- [ ] T063 Run the automatic checks of quickstart.md (`fmt`, `clippy`, `cargo test --workspace`, `cargo test -p tolocha-player --features mpv`), `cargo deny check` and core coverage ≥ 85 %; run the engine tests also against mpv 0.42.0 (research.md)
- [ ] T064 Run quickstart.md steps 1 to 10 on Linux with keyboard, mouse only and D-pad keys only, plus SC-003 (side list under 200 ms and 60 fps with 50,000 channels), SC-004 and SC-006; record results in `specs/003-player-controls/validation.md`, comparing memory and channel change with T001 (SC-005)
- [ ] T065 Repeat quickstart.md steps 2 to 8 on the Android emulator or TV box, including compact portrait layout and the Info and Play/Pause remote keys; record in `specs/003-player-controls/validation.md` (ejecuta el usuario en la caja) (depends on T064)

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (1)**: sin dependencias; T001 antes de cualquier cambio de código.
- **Foundational (2)**: depende de Setup y BLOQUEA todas las historias.
- **Historias (3 a 8)**: dependen de la fase 2.
- **Polish (9)**: depende de las historias que se vayan a entregar.

### User Story Dependencies

```text
Fase 2 ──► US1 (P1)
       ──► US2 (P1)
       ──► US3 (P2)
       ──► US4 (P2) ──► US5 (P2)
       ──► US6 (P3)
```

- US1, US2, US3, US4 y US6 son independientes entre sí en su comportamiento.
- US5 reutiliza de US4 las pistas, el menú y el almacén.
- US4 reinicia el desplazamiento temporal de US3 si existe; US6 muestra los segundos de búfer como
  no disponibles mientras US3 no esté.
- Casi todas tocan `controllers/player.rs`, `views/player.slint` y `app/player.rs`: se hacen en orden
  de prioridad, no a la vez.

### Parallel Opportunities

- Setup: T002 y T003.
- Fase 2: T012 en paralelo con T008 a T011.
- En cada historia, las pruebas marcadas [P] (archivos distintos).
- Polish: T058 a T062.

## Parallel Example per User Story

| Historia | En paralelo |
|---|---|
| US1 | T013 (`tests/browse.rs`) y T014 (`tests/player.rs`) |
| US2 | T020 (UI) y T021 (motor simulado) |
| US3 | T026, T027 y T028 |
| US4 | T036, T037 y T038 |
| US5 | T046 y T047 |
| US6 | T052 y T053 |

## Implementation Strategy

### MVP First

1. Fases 1 y 2 (incluyen la corrección del límite de memoria).
2. Fase 3 (US1) y validar la lista lateral de forma independiente.

### Incremental Delivery

US1 → US2 → US3 → US4 → US5 → US6, validando en cada checkpoint. La 0.3.0 se publica con todo
implementado y validado, y solo cuando el usuario lo decida.

## Notes

- Commits en inglés según Conventional Commits, sin línea de coautoría; se agrupan y se sube a `dev`
  solo cuando el usuario lo pida.
- Marcar cada tarea al terminarla.

---

## Cierre (2026-12-22)

El usuario da la especificación por cerrada tras probar la aplicación, incluida la información del equipo
(FR-035). La 0.3.0 está publicada; FR-035 queda en `dev` para la versión siguiente.

Se cierran sin completar, y por eso siguen sin marcar:

- **T051**: subtítulos DVB (no hay fuente de prueba) y fuentes de los subtítulos de texto en Android.
- **T063**: solo falta probar el motor con mpv 0.42.0. `cargo deny`, la cobertura y Windows pasaron en la CI
  de la PR de la 0.3.0.
- **T064**: el usuario probó la aplicación a su satisfacción, sin anotar cada paso ni medir SC-003 ni la
  memoria con la lista lateral abierta.
- **T065**: no consta un resultado en Android o en la caja de TV.

Lo que falle en ellas se tratará como un error nuevo.
