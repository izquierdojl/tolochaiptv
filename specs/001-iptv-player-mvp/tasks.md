---

description: "Lista de tareas de implementación del MVP de TolochaIPTV"
---

# Tasks: Reproductor IPTV TolochaIPTV — MVP

**Input**: Documentos de diseño en `specs/001-iptv-player-mvp/`

**Prerequisites**: [plan.md](./plan.md), [spec.md](./spec.md), [research.md](./research.md),
[data-model.md](./data-model.md), [contracts/](./contracts/), [quickstart.md](./quickstart.md)

**Tests**: OBLIGATORIOS en el núcleo y la persistencia (constitución, principio IV: TDD). Las
tareas de test de cada fase se escriben primero y DEBEN fallar antes de implementar. En la UI y la
plataforma se incluyen tests de acciones y de tema.

**Organization**: Tareas agrupadas por historia de usuario para implementar y probar cada una de
forma independiente.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Puede ejecutarse en paralelo (archivos distintos, sin dependencias pendientes)
- **[Story]**: Historia de usuario a la que pertenece (US1…US7)
- Las rutas son relativas a la raíz del repositorio (estructura de [plan.md](./plan.md#source-code-repository-root))

---

## Phase 1: Setup (infraestructura compartida)

**Purpose**: Crear el workspace, las herramientas y la CI.

- [X] T001 Create Cargo workspace `Cargo.toml` with members `crates/tolocha-core`, `crates/tolocha-store`, `crates/tolocha-net`, `crates/tolocha-player`, `crates/tolocha-ui`, `crates/tolocha-app`, `edition = "2024"`, `rust-version = "1.95"`, `license = "GPL-3.0-or-later"`, shared `[workspace.dependencies]` with the versions in research.md R-01…R-12, and `[workspace.lints]` (`clippy::unwrap_used`, `clippy::expect_used` = deny; `unsafe_code` = forbid, overridden only in `tolocha-player` and `tolocha-app`)
- [X] T002 Create `rust-toolchain.toml` pinning 1.100.1 with components rustfmt, clippy, llvm-tools-preview and Android targets `aarch64-linux-android`, `armv7-linux-androideabi`, `x86_64-linux-android`
- [X] T003 [P] Scaffold the six crates with empty `lib.rs`/`main.rs`, crate-level docs and `#![forbid(unsafe_code)]` where applicable, following the dependency graph in plan.md (`crates/*/Cargo.toml`, `crates/*/src/lib.rs`, `crates/tolocha-app/src/main.rs`)
- [X] T004 [P] Create `rustfmt.toml` and `clippy.toml` (allow `unwrap`/`expect` in tests via `allow-unwrap-in-tests`, `allow-expect-in-tests`)
- [X] T005 [P] Create `deny.toml` allowing only GPL-3.0-compatible licenses (MIT, Apache-2.0, BSD-2/3-Clause, ISC, Zlib, Unicode-3.0, CDLA-Permissive-2.0, LGPL-2.1-or-later, GPL-3.0-only, GPL-3.0-or-later), denying yanked crates and RUSTSEC advisories, banning `bincode` (research.md R-07)
- [X] T006 [P] Create `CHANGELOG.md` (Keep a Changelog, section Unreleased) and update `.gitignore` with `target/`, `fuzz/artifacts/`, `fuzz/corpus/`, `platform/android/app/src/main/jniLibs/`, `platform/android/.gradle/`
- [X] T007 Create CI workflow `.github/workflows/ci.yml`: jobs fmt, clippy `-D warnings`, `cargo deny check`, `cargo test --workspace` on Linux (blocking) and Windows (`continue-on-error: true`), coverage with `cargo llvm-cov -p tolocha-core -p tolocha-store --fail-under-lines 85`; install libmpv-dev ≥ 0.38 on Linux
- [X] T008 [P] Create fuzz workflow `.github/workflows/fuzz.yml`: nightly toolchain, `cargo fuzz run parse_m3u` 5 min on PRs and 1 h on a nightly schedule
- [X] T009 [P] Create benchmark workflow `.github/workflows/bench.yml`: runs `cargo bench` on base and PR in the same job and fails above 110 % with github-action-benchmark (`alert-threshold: "110%"`, `fail-on-alert: true`) (research.md R-13); the end-to-end startup/memory step is added by T114
- [X] T010 [P] Create Android CI workflow `.github/workflows/android.yml`: builds/caches libmpv via `platform/android/scripts/build-libmpv.sh`, then `cargo ndk` for the three ABIs and `gradlew assembleDebug` (blocking)

---

## Phase 2: Foundational (prerrequisitos bloqueantes)

**Purpose**: Tipos del dominio, puertos, almacén, tema, foco, shell de la app y spikes que todas
las historias necesitan.

**⚠️ CRITICAL**: Ninguna historia puede empezar hasta completar esta fase. Los spikes S-1 y S-3
bloquean además la UI de reproducción (US2).

### Spikes (research.md, "Spikes obligatorios")

- [X] T011 Spike S-1: prototype mpv render API under a Slint window with a semi-transparent overlay (FemtoVG on Linux X11/Wayland; Skia GLES on Android), saving/restoring GL state around `render`; record results in `specs/001-iptv-player-mvp/research.md` (section Spikes) validated on the application itself instead of a throwaway example (Linux X11/Wayland, Android emulator); 60 fps at 1080p and Android TV hardware moved to specification 002
- (trasladada a la especificación 002) T012 [P] Spike S-2: measure `video-sync=display-resample` with `report_swap` and `display-fps-override` at 50/60 Hz for 30 min on Linux; record go/no-go in `specs/001-iptv-player-mvp/research.md`
- (trasladada a la especificación 002) T013 [P] Spike S-3: on the 2 GB Android TV box, check `hwdec-current` with `hwdec=mediacodec,mediacodec-copy` inside Slint's EGL context and memory at 1080p; record result in `specs/001-iptv-player-mvp/research.md`
- [X] T014 [P] Spike S-4: cross-compile `ureq`+rustls (aws-lc-rs, fallback ring) and `keyring-core`+`android-native-keyring-store` with cargo-ndk; APK imports a file via SAF, downloads an HTTPS list, stores a secret and checks whether focusing a Slint `TextInput` opens the system keyboard on Android TV; record result in `specs/001-iptv-player-mvp/research.md`. **Done**: cross-compilation, SAF import, HTTP download and system keyboard (emulator). **Moved to specification 002**: HTTPS download on Android and `keyring-core` + `android-native-keyring-store`

### Núcleo: tipos y puertos (TDD)

- [X] T015 [P] Write failing tests for `SecretUrl`/`RedactedUrl` (userinfo, query keys `username|password|token|key|auth`, Xtream path `/live/<u>/<p>/…`, `Debug` prints `SecretUrl(****)`) in `crates/tolocha-core/tests/redact.rs`
- [X] T016 Implement `SecretUrl`, `RedactedUrl` and credential detection in `crates/tolocha-core/src/redact.rs` (contracts/core-services.md `redact`; FR-045)
- [X] T017 [P] Define domain types in `crates/tolocha-core/src/model.rs`: `PlaylistId`, `Playlist` (data-model.md Playlist.name, Playlist.source, Playlist.user_agent, Playlist.referrer, Playlist.refresh, Playlist.last_success_at, Playlist.last_attempt, Playlist.last_used_at, Playlist.content_hash), `PlaylistSource`, `RefreshPolicy`, `LoadOutcome`, `LoadError`, `Group` (data-model.md Group.name, Group.position, Group.channel_range), `GroupRef`, `Channel` (data-model.md Channel.index, Channel.name, Channel.url, Channel.group, Channel.logo, Channel.tvg_id, Channel.number, Channel.user_agent, Channel.referrer, Channel.protocol, Channel.key, Channel.search_key), `StreamProtocol`, `Favorite`, `HistoryEntry`, `Settings` (data-model.md Settings.language, Settings.startup_channel, Settings.active_playlist, Settings.insecure_secret_warning_shown), `Language`, `StartupChannel`, `Timestamp`
- [X] T018 [P] Write failing tests for `Playlist` name validation (data-model.md Playlist.name: 1–80 chars after trim; uniqueness case-insensitive is enforced by `Library`, tested in T046) in `crates/tolocha-core/tests/model.rs`
- [X] T019 Implement `PlaylistName` validation and `PlaylistSource` redacted `Display`/`Debug` in `crates/tolocha-core/src/model.rs`
- [X] T020 [P] Define ports `Fetcher`, `FetchRequest`, `Store`, `SecretStore`, `SecretBackend`, `LogoCache`, `LogoLookup`, `Clock`, `CancelToken` and error enums with `thiserror` in `crates/tolocha-core/src/ports.rs` (contracts/core-services.md)
- [X] T021 [P] Implement test doubles `MemStore`, `FakeFetcher` (scripted bodies, delays, errors), `FakeClock`, `MemSecretStore`, `MemLogoCache` in `crates/tolocha-core/src/testing.rs` behind feature `testing`
- [X] T022 [P] Write failing tests for `normalize_name` (NFKD, combining marks removed, lowercase, punctuation → space, collapse) and quality-suffix stripping including "keeps last token if empty" in `crates/tolocha-core/tests/normalize.rs` (data-model.md ChannelKey)
- [X] T023 Implement `normalize_name`, `strip_quality_suffixes` and `search_tokens` in `crates/tolocha-core/src/normalize.rs` using `unicode-normalization` (research.md R-08)
- [X] T024 [P] Add proptest properties (idempotence, no panic, output has no combining marks or uppercase) in `crates/tolocha-core/tests/normalize_props.rs`

### Persistencia base (TDD)

- [X] T025 [P] Write failing tests for opening the DB, pragmas (WAL, `foreign_keys=ON`) and running migrations idempotently in `crates/tolocha-store/tests/db.rs`
- [X] T026 Implement `Db` (single owner thread, command channel) with pragmas and migration runner in `crates/tolocha-store/src/db.rs`, and migration `crates/tolocha-store/src/migrations/0001_init.sql` with the schema in data-model.md ("Esquema de persistencia")
- [X] T027 [P] Write failing tests for `Store::settings`/`save_settings` defaults (data-model.md Settings.language default from system locale via research.md R-21 behind a `SystemLocale` port, Settings.startup_channel default `None`) in `crates/tolocha-store/tests/settings.rs`
- [X] T028 Implement `SqliteStore` settings and playlist CRUD (data-model.md Playlist.id assigned by the store and immutable; `playlists`, `upsert_playlist`, `delete_playlist` with cascade) in `crates/tolocha-store/src/store.rs`

### UI y aplicación base

- [X] T029 [P] Create `crates/tolocha-ui/ui/theme.slint` with a `global Theme` exposing every token of `docs/identidad-visual.md` (colors, typography scale desktop/TV, radii, spacing, row heights, focus ring/fill, overscan margin, motion durations)
- [X] T030 [P] Write a test in `crates/tolocha-ui/tests/theme_tokens.rs` that fails if any `.slint` file outside `theme.slint` contains a color literal (`#rrggbb`, `rgb(`) and that checks the contrast ratios listed in `docs/identidad-visual.md` (≥ 4.5:1) (SC-013, principle X)
- [X] T031 [P] Implement `FormFactor` detection (TV when Android UI mode is television via `android-activity` configuration; Desktop when logical width ≥ 840 px; Compact otherwise; recomputed on resize/rotation) in `crates/tolocha-ui/src/form_factor.rs` with tests in `crates/tolocha-ui/tests/form_factor.rs`, and expose it to `Theme` so scales and row heights follow `docs/identidad-visual.md` "Disposiciones" (FR-041)
- [X] T032 [P] Define `Action` enum and key→action mapping for keyboard and D-pad per contracts/input-actions.md in `crates/tolocha-ui/src/input.rs`, with tests in `crates/tolocha-ui/tests/input_map.rs`
- [X] T033 Implement spatial focus manager (single focus, restore per view, nearest element by direction, digit buffer max 5 with 1.5 s commit, repeat throttling) in `crates/tolocha-ui/src/focus.rs` with tests in `crates/tolocha-ui/tests/focus.rs` (contracts/input-actions.md "Reglas")
- [X] T034 [P] Create reusable focusable components (`FocusRow`, `FocusButton`, `TopBar`, `Toast`, `ConfirmDialog`, `Monogram`) using `Theme` in `crates/tolocha-ui/ui/components/*.slint` (FR-040, FR-042, FR-051)
- [X] T035 [P] Set up bundled translations: `crates/tolocha-ui/build.rs` with `with_bundled_translations`, `crates/tolocha-ui/i18n/es/LC_MESSAGES/tolocha-ui.po` and `en/…/tolocha-ui.po` (Slint uses the package name as the translation domain); all UI strings use `@tr()` (research.md R-11)
- [X] T036 Implement app shell in `crates/tolocha-app/src/main.rs` and `crates/tolocha-app/src/app.rs`: data/cache dir resolution, `SystemLocale` implementations (`sys-locale` on desktop, `android-activity` configuration on Android; research.md R-21), `--data-dir`, logger (`crates/tolocha-app/src/logging.rs`: stderr + 1 MB rotating file, `android_logger` on Android, only `RedactedUrl` in messages), worker thread pool, dependency injection of ports, root window with `FocusScope` dispatching `Action`s
- [X] T037 [P] Implement platform modules `crates/tolocha-app/src/platform/linux.rs`, `windows.rs` and `android.rs` (`android_main` with `#[unsafe(no_mangle)]` + `// SAFETY:`; `init_with_event_listener` mapping ChannelUp/Down, Info, Search and media keys to `Action`) (research.md R-03)
- [X] T038 [P] Create Android Gradle project `platform/android/` (Kotlin `TolochaActivity` subclassing NativeActivity in `platform/android/app/src/main/java/io/github/izquierdojl/tolochaiptv/TolochaActivity.kt`, minSdk 26, dark theme forced in `res/values/themes.xml` even when the system is light, `LEANBACK_LAUNCHER`, `android:banner` from `assets/branding/emblem.svg`, leanback/touchscreen `required="false"`, jniLibs per ABI) and `platform/android/scripts/build-libmpv.sh` wrapping mpv-android buildscripts (research.md R-14)
- [X] T039 [P] Generate app icons and Android TV banner from `assets/branding/emblem.svg` into `assets/branding/generated/` and `platform/android/app/src/main/res/` with script `assets/branding/generate.sh` (FR-053)

**Checkpoint**: Base lista; spikes documentados. Las historias pueden empezar.

---

## Phase 3: User Story 1 - Añadir y ver una lista (Priority: P1) 🎯 MVP

**Goal**: Añadir una lista por URL o archivo, procesarla de forma tolerante y ver sus grupos y canales.

**Independent Test**: En perfil limpio, añadir `basic.m3u` por URL y por archivo; ver grupos y
canales. Repetir con listas sucias e inválidas (quickstart.md Q1–Q3).

### Tests for User Story 1 (TDD) ⚠️

- [X] T040 [P] [US1] Create dirty fixtures listed in contracts/m3u-grammar.md ("Fixtures obligatorios") in `crates/tolocha-core/tests/fixtures/` and generator example `crates/tolocha-core/examples/gen_fixture.rs` (deterministic `huge_50k.m3u`)
- [X] T041 [P] [US1] Write failing parser tests per fixture (counts of channels/skipped/duplicates, encodings, attributes, `#EXTVLCOPT`, `#EXTGRP`, unsupported schemes, global rejection `NotM3u`/`Empty`, HLS master detection) in `crates/tolocha-core/tests/m3u_parser.rs`
- [X] T042 [P] [US1] Write failing tests for incremental parsing (same result for any chunk split) and the 64 KiB line limit in `crates/tolocha-core/tests/m3u_incremental.rs`
- [X] T043 [P] [US1] Add proptest "never panics, any bytes" and "chunking invariance" properties in `crates/tolocha-core/tests/m3u_props.rs`
- [X] T044 [P] [US1] Write failing tests for `ChannelKey` derivation (unique tvg-id, duplicate tvg-id falls back to name, tie-break by group then order) in `crates/tolocha-core/tests/identity.rs` (data-model.md Channel.key, ChannelKey)
- [X] T045 [P] [US1] Write failing tests for snapshot round-trip, header/version/digest rejection and atomic write in `crates/tolocha-store/tests/snapshot.rs`
- [X] T046 [P] [US1] Write failing `Library` tests with `FakeFetcher`/`MemStore`: add by URL, by `File` path and by `ImportedFile` (data-model.md Playlist.source), duplicate name rejected case-insensitively (data-model.md Playlist.name), proposed name, progress events, cancel, `LoadOutcome` reporting, failure keeps previous snapshot, credentials go to `SecretStore` only, in `crates/tolocha-core/tests/library_add.rs`

### Implementation for User Story 1

- [X] T047 [US1] Implement incremental tolerant M3U parser (line splitter with CR/LF/CRLF, UTF-8 with Windows-1252 fallback via `encoding_rs`, attribute tokenizer with recovery, EXTINF/EXTVLCOPT/EXTGRP handling, protocol detection, duplicates) in `crates/tolocha-core/src/m3u.rs` per contracts/m3u-grammar.md, populating data-model.md Channel.name, Channel.url, Channel.logo (http(s) only), Channel.tvg_id (empty → None), Channel.user_agent, Channel.referrer, Channel.protocol and Group.name (empty → ungrouped; the UI shows the translated "Sin grupo")
- [X] T048 [US1] Implement `PlaylistSnapshot` builder (channels ordered by group then appearance, `groups`, `by_key`, `by_number` with data-model.md Channel.number rule: unique positive `tvg-chno` else `index + 1`) in `crates/tolocha-core/src/snapshot.rs`
- [X] T049 [US1] Implement `ChannelKey` derivation in `crates/tolocha-core/src/identity.rs` (data-model.md ChannelKey, Channel.key)
- [X] T050 [US1] Implement `Library::add`, `Library::load` (streaming fetch → parser, progress, `CancelToken`, data-model.md Playlist.content_hash (BLAKE3, research.md R-19) skip, name proposal from file name/domain, case-insensitive unique name per data-model.md Playlist.name, default data-model.md Playlist.refresh by source kind) in `crates/tolocha-core/src/library.rs`
- [X] T051 [P] [US1] Implement snapshot persistence with `postcard` (header `TOLO`, version, length, BLAKE3 digest of the payload; temp file + rename) in `crates/tolocha-store/src/snapshot.rs` (research.md R-07)
- [X] T052 [P] [US1] Implement `UreqFetcher` (timeouts per research.md R-05, User-Agent/Referer headers, streaming reader, 2 retries with 1 s/3 s for transient errors, error mapping without URLs) in `crates/tolocha-net/src/lib.rs` with tests against a local `std::net::TcpListener` server in `crates/tolocha-net/tests/fetch.rs`
- [X] T053 [P] [US1] Write failing tests then implement `SecretStore` backends: `keyring-core` system store per platform and `OwnerOnlyFile` (`secrets.json`, mode 0600) fallback with availability probe in `crates/tolocha-store/src/secrets.rs` and `crates/tolocha-store/tests/secrets.rs` (research.md R-10; FR-046)
- [X] T054 [P] [US1] Define `FilePicker` trait (`pick_playlist() -> Option<PickedFile>`) in `crates/tolocha-ui/src/file_picker.rs` and implement the desktop picker with `rfd` (`xdg-portal` on Linux, native on Windows) in `crates/tolocha-app/src/platform/file_picker_desktop.rs`, producing data-model.md Playlist.source `File { path }` (research.md R-18)
- [X] T055 [P] [US1] Implement Android SAF import: `ACTION_OPEN_DOCUMENT` launch and `onActivityResult` copy to `files/imports/<id>.m3u` in `platform/android/app/src/main/java/io/github/izquierdojl/tolochaiptv/TolochaActivity.kt`, and the JNI bridge (`jni` crate, exported callback with `#[unsafe(no_mangle)]` + `// SAFETY:`) in `crates/tolocha-app/src/platform/file_picker_android.rs`, producing data-model.md Playlist.source `ImportedFile { original_name, stored }` (research.md R-18)
- [X] T056 [US1] Implement Slint models over `Arc<PlaylistSnapshot>` (groups model, channels-of-group model without copying rows) in `crates/tolocha-ui/src/models.rs`
- [X] T057 [US1] Build welcome view with emblem, empty-state illustration and single "Añadir lista" action in `crates/tolocha-ui/ui/views/welcome.slint` (acceptance 1.1; FR-053, FR-054)
- [X] T058 [P] [US1] Write failing playlist-form controller tests with a `FakeFilePicker` (cancel keeps the form intact; a picked desktop path fills data-model.md Playlist.source `File`; an Android import fills `ImportedFile`; errors preserve typed input) in `crates/tolocha-ui/tests/playlist_form.rs`
- [X] T059 [US1] Build add/edit playlist form (URL or file picker via `FilePicker`, optional name with proposal, optional User-Agent/Referer per data-model.md Playlist.user_agent and Playlist.referrer, progress with cancel, inline error messages preserving input, redacted URL display) in `crates/tolocha-ui/ui/views/playlist_form.slint` and controller `crates/tolocha-ui/src/controllers/playlist_form.rs` (FR-001, FR-004, FR-005, FR-045)
- [X] T060 [US1] Build browse view for the three `FormFactor` layouts (TV/Desktop: groups column + channels column; Compact: groups screen → channels screen with Back) with a virtualized channel `ListView` with name and logo slot (monogram placeholder until US2 logos), "Sin grupo" last, empty groups hidden, in `crates/tolocha-ui/ui/views/browse.slint` and `crates/tolocha-ui/src/controllers/browse.rs` (FR-011, FR-012)
- [X] T061 [US1] Show non-blocking toast "Se ignoraron N entradas no válidas" and first-time insecure-secret warning (data-model.md Settings.insecure_secret_warning_shown) in `crates/tolocha-ui/src/controllers/notifications.rs` (FR-003, FR-046)
- [X] T062 [US1] Wire US1 in `crates/tolocha-app/src/app.rs`: load active playlist snapshot at startup before first frame, run loads on workers, publish snapshots to UI via `invoke_from_event_loop`
- [X] T063 [P] [US1] Add criterion benchmarks `parse_50k` in `crates/tolocha-core/benches/parse.rs` (< 500 ms) and `snapshot_decode_50k` in `crates/tolocha-store/benches/snapshot.rs`
- [X] T064 [P] [US1] Add fuzz target `fuzz/fuzz_targets/parse_m3u.rs` and `fuzz/Cargo.toml`

**Checkpoint**: US1 completa y validada con quickstart.md Q1–Q3.

---

## Phase 4: User Story 2 - Navegar y reproducir (Priority: P1)

**Goal**: Reproducir con una activación, hacer zapping, saltar por número, panel superpuesto,
errores claros, volver sin perder la posición y logos en caché.

**Independent Test**: quickstart.md Q5, Q8, Q9, Q10 con las tres formas de entrada.

**Depends on**: T011 (S-1) y T013 (S-3) documentados.

### Tests for User Story 2 (TDD) ⚠️

- [X] T065 [P] [US2] Write failing `Navigator` tests (visible groups order, circular prev/next within group, jump by number incl. not found) in `crates/tolocha-core/tests/navigator.rs` (data-model.md Channel.number)
- [X] T066 [P] [US2] Write failing `playback::Session` tests with `FakeEngine` and `FakeClock`: Opening→Playing on `FirstFrame`; 10 s timeout→Failed; `StreamLost`→Reconnecting 1/2/4 s→Failed; new play cancels timers; `Unsupported` fails without calling `play`; `PlaybackEvent::Played` emitted once on `FirstFrame` and never written to the store in `crates/tolocha-core/tests/playback.rs` (contracts/player-engine.md)
- [X] T067 [P] [US2] Write failing tests for header resolution (channel > playlist > app default; data-model.md Channel.user_agent, Channel.referrer, Playlist.user_agent, Playlist.referrer) in `crates/tolocha-core/tests/headers.rs` (FR-022b)
- [X] T068 [P] [US2] Write failing `LogoCache` tests (hit/miss, LRU eviction at 64 MB, failure suppressed 24 h, URL stored only as hash, >512 KB rejected) in `crates/tolocha-store/tests/logos.rs` (data-model.md LogoCacheEntry.url_hash, LogoCacheEntry.file, LogoCacheEntry.size_bytes, LogoCacheEntry.last_used_at, LogoCacheEntry.status)

### Implementation for User Story 2

- [X] T069 [US2] Implement `Navigator` in `crates/tolocha-core/src/navigator.rs` (FR-011, FR-015, FR-016)
- [X] T070 [US2] Implement `playback::Session` state machine (emitting data-model.md PlaybackEvent `Played`) and header resolution in `crates/tolocha-core/src/playback.rs` (data-model.md "Reproducción"; FR-017, FR-019, FR-020, FR-021, FR-022a, FR-022b)
- [X] T071 [P] [US2] Define `PlayerEngine`, `VideoSurface`, `PlayRequest`, `EngineEvent`, `EngineError` and `FakeEngine` in `crates/tolocha-player/src/{lib.rs,fake.rs}` (contracts/player-engine.md)
- [X] T072 [US2] Implement `MpvEngine` with `libmpv2` (options table of research.md R-04, per-`loadfile` user-agent/referrer, property observation, `END_FILE` error mapping, `FirstFrame` timing from first render after `PLAYBACK_RESTART`) in `crates/tolocha-player/src/mpv/engine.rs`; all `unsafe` confined to `crates/tolocha-player/src/mpv/` with `// SAFETY:` comments — *Nota: `EngineError::Http` no se emite (libmpv no expone el código HTTP en `END_FILE`); los fallos de carga se informan como `Network`. `MpvEngine::headless()` (vo/ao null) para tests.*
- [X] T073 [US2] Implement `MpvVideoSurface` (render context in `RenderingSetup`, render in `BeforeRendering` with GL state save/restore, `report_swap`, teardown/recreate on Android pause, X11/Wayland display params for vaapi) in `crates/tolocha-player/src/mpv/surface.rs` and hook it via `set_rendering_notifier` in `crates/tolocha-ui/src/video.rs` — *Nota: validado en Linux X11/Wayland (research.md, resultados de S-1). Falta en Android la recreación tras pausa y pasar `X11_DISPLAY`/`WL_DISPLAY` para vaapi sin copia (hoy `vaapi-copy`).*
- [X] T074 [P] [US2] Implement `FsLogoCache` (data-model.md LogoCacheEntry.url_hash as BLAKE3, LogoCacheEntry.file as original bytes ≤ 512 KB with no image decoding (research.md R-20), LogoCacheEntry.size_bytes with 64 MB LRU on LogoCacheEntry.last_used_at, LogoCacheEntry.status with 24 h failure suppression) in `crates/tolocha-store/src/logos.rs` and a logo loader in `crates/tolocha-app/src/logos.rs` (4 concurrent downloads, visible rows first, no retries) (FR-013) — *Nota: solo PNG y JPEG; los demás formatos muestran el monograma.*
- [X] T075 [US2] Show logos with `Monogram` fallback (8 stable tones, two initials) in channel rows: `crates/tolocha-ui/ui/components/channel_row.slint` and tone/initials logic in `crates/tolocha-core/src/monogram.rs` with tests in `crates/tolocha-core/tests/monogram.rs` (FR-012, FR-052)
- [X] T076 [US2] Build player view: transparent full-screen video area, overlay panel (channel, group, number, state; 150 ms in, hides after 4 s), digit-entry display, error panel with Retry/Next, "Reconectando…" and "Formato no soportado" in `crates/tolocha-ui/ui/views/player.slint` and `crates/tolocha-ui/src/controllers/player.rs` (FR-017, FR-019, FR-020, FR-022a)
- [X] T077 [US2] Wire zapping actions (Up/Down, Channel±, wheel), digit jump, `ShowOverlay`, `Back` restoring focus and scroll position in `crates/tolocha-ui/src/controllers/player.rs` and `crates/tolocha-ui/src/controllers/browse.rs` (FR-014, FR-015, FR-016, FR-018)
- [X] T078 [US2] Add diagnostic mode `--bench-zap` (20 zaps, JSON with first-frame times) and on-screen fps counter in `crates/tolocha-app/src/diagnostics.rs` (SC-004, SC-006)

**Checkpoint**: US1 + US2 forman el producto mínimo utilizable; validar con quickstart.md Q5, Q8–Q10.

---

## Phase 5: User Story 3 - Buscar (Priority: P1)

**Goal**: Búsqueda instantánea, sin distinguir mayúsculas ni acentos y tolerante a erratas, con
ámbito lista o grupo.

**Independent Test**: quickstart.md Q7 con la lista de 50.000 canales.

### Tests for User Story 3 (TDD) ⚠️

- [X] T079 [P] [US3] Write failing tests for bounded OSA distance (k=1/k=2, early exit, transpositions) in `crates/tolocha-core/tests/osa.rs`
- [X] T080 [P] [US3] Write failing `SearchIndex` tests: spec examples ("TELEMADRID", "telemadri", "andalucia", "telemafrid"), ranking exact > prefix > contains > approximate then channel number, scope group/list, hidden groups excluded, no results, in `crates/tolocha-core/tests/search.rs` (data-model.md Channel.search_key; FR-025…FR-027)
- [X] T081 [P] [US3] Add proptest: every channel is found by its own exact normalized name; no panic on any query, in `crates/tolocha-core/tests/search_props.rs`

### Implementation for User Story 3

- [X] T082 [US3] Implement bounded banded OSA in `crates/tolocha-core/src/search/osa.rs` (research.md R-08)
- [X] T083 [US3] Implement `SearchIndex` (contiguous token buffer, length prefilter, ranking, scope) and background build from snapshot in `crates/tolocha-core/src/search/mod.rs`
- [X] T084 [US3] Implement cancellable search worker (each keystroke cancels the previous query) in `crates/tolocha-app/src/search_worker.rs`
- [X] T085 [US3] Build search view (field focused on open, system on-screen keyboard on TV or, if spike S-4 showed it does not open, the in-app D-pad keyboard `crates/tolocha-ui/ui/components/osk.slint` (research.md R-03), scope toggle "Este grupo"/"Toda la lista", live results, "Sin resultados", activating a result plays it and zapping follows its group) in `crates/tolocha-ui/ui/views/search.slint` and `crates/tolocha-ui/src/controllers/search.rs`; `OpenSearch` via `/`, Ctrl+F and visible button (FR-023, FR-024, FR-026) — desktop done; the in-app D-pad keyboard waits for spike S-4 (T014)
- [X] T086 [P] [US3] Add criterion benchmark `search_query_50k` (< 100 ms per keystroke) in `crates/tolocha-core/benches/search.rs` (SC-005)

**Checkpoint**: Las tres historias P1 funcionan de forma independiente.

---

## Phase 6: User Story 4 - Favoritos (Priority: P2)

**Goal**: Marcar, desmarcar y reordenar favoritos, que se conservan aunque cambien las URLs.

**Independent Test**: quickstart.md Q11.

### Tests for User Story 4 (TDD) ⚠️

- [X] T087 [P] [US4] Write failing tests for favorites (toggle, unique per playlist, compact reordering, `NotAvailable` state and recovery) in `crates/tolocha-core/tests/favorites.rs` (data-model.md Favorite.key, Favorite.position, Favorite.last_known_name, Favorite.state)
- [X] T088 [P] [US4] Write failing reconciliation tests: favorites survive URL, group and quality-suffix changes; tie-break key degrades to `name:<base>` when the duplicate disappears; unmatched → `NotAvailable` in `crates/tolocha-core/tests/reconcile.rs` (data-model.md ChannelKey "Conciliación al actualizar"; SC-010)
- [X] T089 [P] [US4] Write failing store tests for `favorites`/`set_favorites` in `crates/tolocha-store/tests/favorites.rs`

### Implementation for User Story 4

- [X] T090 [US4] Implement `Favorites` service (data-model.md Favorite.key, Favorite.position, Favorite.last_known_name, Favorite.state) in `crates/tolocha-core/src/favorites.rs` and key reconciliation in `crates/tolocha-core/src/identity.rs` (FR-028, FR-029, FR-034, FR-035)
- [X] T091 [US4] Implement favorites persistence in `crates/tolocha-store/src/store.rs`
- [X] T092 [US4] Add "Favoritos" special group first in browse, star indicator, `ToggleFavorite` from list, context menu and player, "No disponible" rows with remove action, in `crates/tolocha-ui/ui/views/browse.slint`, `crates/tolocha-ui/ui/components/context_menu.slint` and `crates/tolocha-ui/src/controllers/favorites.rs` — list and context menu done; toggling from the player arrives with the player view (T076)
- [X] T093 [US4] Implement "Mover" mode (drag and drop with mouse; arrows/D-pad + confirm/cancel) for reordering in `crates/tolocha-ui/src/controllers/favorites.rs` (contracts/input-actions.md `MoveItem`)
- [X] T094 [P] [US4] Add criterion benchmark `reconcile_50k` in `crates/tolocha-core/benches/reconcile.rs`

**Checkpoint**: US4 validada de forma independiente.

---

## Phase 7: User Story 5 - Historial (Priority: P2)

**Goal**: "Vistos recientemente" y retomar el último canal con una acción.

**Independent Test**: quickstart.md Q12.

### Tests for User Story 5 (TDD) ⚠️

- [X] T095 [P] [US5] Write failing tests for history (no duplicates, most recent first, max 50 with eviction, clear) in `crates/tolocha-core/tests/history.rs` and `crates/tolocha-store/tests/history.rs` (data-model.md HistoryEntry.key, HistoryEntry.played_at, HistoryEntry.last_known_name)

### Implementation for User Story 5

- [X] T096 [US5] Implement `History` service (data-model.md HistoryEntry.key, HistoryEntry.played_at, HistoryEntry.last_known_name; max 50) in `crates/tolocha-core/src/history.rs`, `record_play`/`history`/`clear_history` in `crates/tolocha-store/src/store.rs`, and subscribe it to `PlaybackEvent::Played` in `crates/tolocha-app/src/app.rs` (FR-030, FR-032) — until the engine (T072) emits `Played`, a play request is recorded as played
- [X] T097 [US5] Add "Vistos recientemente" special group after Favoritos and "Borrar historial" with confirmation in `crates/tolocha-ui/src/controllers/browse.rs` and `crates/tolocha-ui/ui/views/browse.slint`
- [X] T098 [US5] Add prominent "Continuar: <canal>" action on startup when history exists in `crates/tolocha-ui/ui/views/browse.slint` and `crates/tolocha-ui/src/controllers/startup.rs` (FR-031) — implemented in `controllers/browse.rs` (`Column::Resume`) and `tolocha-app/src/app/personal.rs`

**Checkpoint**: US5 validada de forma independiente.

---

## Phase 8: User Story 6 - Varias listas (Priority: P2)

**Goal**: Gestionar varias listas, cambiar la activa y actualizarlas en segundo plano.

**Independent Test**: quickstart.md Q13.

### Tests for User Story 6 (TDD) ⚠️

- [X] T099 [P] [US6] Write failing `Library` tests: rename (unique name), edit source triggers refresh, delete active selects most recently used (data-model.md Playlist.last_used_at) or none, per-playlist isolation of favorites/history/hidden groups, in `crates/tolocha-core/tests/library_manage.rs` (FR-006, FR-009, FR-033)
- [X] T100 [P] [US6] Write failing `RefreshScheduler` tests with `FakeClock`: `OnStartup`, `Daily`, `Never`; offline postpones silently; failure keeps snapshot and records data-model.md Playlist.last_attempt, in `crates/tolocha-core/tests/refresh.rs` (data-model.md Playlist.refresh; FR-007, FR-008)

### Implementation for User Story 6

- [X] T101 [US6] Implement rename, edit source, delete (cascade + secret delete), activate in `crates/tolocha-core/src/library.rs`
- [X] T102 [US6] Implement `RefreshScheduler` and atomic snapshot publication with reconciliation in `crates/tolocha-core/src/refresh.rs`
- [X] T103 [US6] Build playlist switcher (name, last update, status) reachable from every browse view, and playlist manager (rename, edit, refresh now, refresh policy, delete with confirmation) in `crates/tolocha-ui/ui/views/playlists.slint` and `crates/tolocha-ui/src/controllers/playlists.rs`
- [X] T104 [US6] Ensure background refresh never interrupts playback and stops playback when the active playlist is deleted, in `crates/tolocha-app/src/app.rs` — *Nota: la actualización corre en workers y publica el snapshot sin cambiar de vista; detener la reproducción al borrar la lista activa queda enganchado en `delete_playlist` (app/manage.rs) a la espera del motor (T072).*

**Checkpoint**: US6 validada de forma independiente.

---

## Phase 9: User Story 7 - Ajustes básicos (Priority: P3)

**Goal**: Idioma, canal de arranque y grupos ocultos.

**Independent Test**: quickstart.md Q15.

### Tests for User Story 7 (TDD) ⚠️

- [X] T105 [P] [US7] Write failing tests for hidden groups (excluded from navigation, zapping and search; survive refresh by normalized name; empty `group_norm` = Sin grupo) in `crates/tolocha-core/tests/hidden_groups.rs` and `crates/tolocha-store/tests/hidden_groups.rs` (data-model.md HiddenGroup.playlist_id, HiddenGroup.group_norm)

### Implementation for User Story 7

- [X] T106 [US7] Implement hidden groups keyed by data-model.md HiddenGroup.playlist_id and HiddenGroup.group_norm in `crates/tolocha-core/src/navigator.rs`, `crates/tolocha-core/src/search/mod.rs` and `crates/tolocha-store/src/store.rs` (FR-038, FR-027)
- [X] T107 [US7] Build settings view (language es/en applied immediately via `select_bundled_translation`, startup channel None/LastWatched, per-playlist group visibility) in `crates/tolocha-ui/ui/views/settings.slint` and `crates/tolocha-ui/src/controllers/settings.rs` (data-model.md Settings.language, Settings.startup_channel; FR-036, FR-037)
- [X] T108 [US7] Implement startup channel autoplay in `crates/tolocha-ui/src/controllers/startup.rs` — *Nota: `startup_action` decide; la reproducción real llega con el motor (T072), hasta entonces se registra en el historial.*
- [X] T109 [P] [US7] Complete English and Spanish translations in `crates/tolocha-ui/i18n/en/LC_MESSAGES/tolocha.po` and `crates/tolocha-ui/i18n/es/LC_MESSAGES/tolocha.po`

**Checkpoint**: Las siete historias funcionan.

---

## Phase 10: Polish & Cross-Cutting Concerns

**Purpose**: Privacidad, rendimiento de extremo a extremo, empaquetado y validación final.

- [X] T110 [P] Add privacy test that runs a full scripted scenario with credentialed URLs and asserts no credential appears in captured logs or UI strings, in `crates/tolocha-app/tests/privacy.rs` (SC-011, FR-045)
- [X] T111 [P] Add test asserting no network request occurs without a user action or configured refresh (scripted startup with `FakeFetcher` counting calls) in `crates/tolocha-app/tests/no_unsolicited_network.rs` (FR-044)
- [X] T112 [P] Add offline integration test: with data cached from a previous run and a `FakeFetcher` that always fails, start the app core and assert the active list, cached logos, favorites, history and search work and no error dialog is raised (refresh postponed silently) in `crates/tolocha-app/tests/offline.rs` (FR-043)
- [X] T113 [P] Add per-view action coverage test (every `Action` available in a view has mouse, keyboard and D-pad bindings) in `crates/tolocha-ui/tests/action_parity.rs` (SC-008)
- [X] T114 Add diagnostic mode `--bench-startup` (time to channel list visible, RSS at idle; JSON output) in `crates/tolocha-app/src/diagnostics.rs`, add a step to `.github/workflows/bench.yml` that runs it 10× under `xvfb-run` with the 50k fixture on base and PR and fails if the median exceeds the budgets (1 s, 180 MB private) or 110 % of base, and profile private memory to stay < 180 MB idle / < 250 MB 1080p (SC-002, SC-007; constitution I)
- [X] T115 [P] Create Flatpak manifest `platform/linux/flatpak/io.github.izquierdojl.TolochaIPTV.yml` (freedesktop 25.08, `codecs-extra`, mpv/libplacebo/libass modules, `--device=dri`), `.desktop` and metainfo (research.md R-15)
- [X] T116 [P] Create AppImage recipe `platform/linux/appimage/build.sh` bundling libmpv/FFmpeg and excluding GL/EGL/VA/NVIDIA libraries
- [X] T117 [P] Create release workflow `.github/workflows/release.yml` (AppImage, Flatpak bundle, APK/AAB for three ABIs, Windows zip best-effort, GPL source offer and license texts of mpv/FFmpeg). **Done** with: AppImage, Flatpak, deb, rpm, msi and a debug APK for `arm64-v8a` and `x86_64`. **Moved to specification 002**: release signing (the AAB is out of scope: only the APK is published on GitHub). `armeabi-v7a` (32-bit) is dropped by decision of the user
- [X] T118 [P] Write user documentation `README.md` (Spanish; install, usage, keyboard/remote shortcuts, privacy, license GPLv3) and `docs/uso.md`
- [X] T119 Update `CHANGELOG.md` with the 0.1.0 entry and set workspace version `0.1.0` in `Cargo.toml`
- (trasladada a la especificación 002) T120 Run quickstart.md validation (sections 1–5) on Linux X11, Linux Wayland and the Android TV reference box; record results and the input parity matrix in `specs/001-iptv-player-mvp/validation.md`

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: sin dependencias.
- **Foundational (Phase 2)**: depende de Setup; BLOQUEA todas las historias. Los spikes T011 y T013
  bloquean además T072–T073 (US2).
- **US1 (Phase 3)**: depende de Foundational.
- **US2 (Phase 4)**: depende de Foundational y de los spikes; usa la vista de navegación de US1
  (T060) para entrar al reproductor.
- **US3 (Phase 5)**: depende de Foundational y del snapshot de US1 (T048).
- **US4, US5, US6 (Phases 6–8)**: dependen de US1. US4 y US5 se integran en la vista de US1; US5
  consume el evento `Played` que emite la sesión de US2 (T070), sin que US2 dependa de US5.
- **US7 (Phase 9)**: depende de US1; los grupos ocultos tocan navegador (US2) y búsqueda (US3).
- **Polish (Phase 10)**: depende de las historias que se vayan a entregar.

### User Story Dependencies (grafo)

```text
Setup → Foundational ─┬─► US1 ─┬─► US2 ─┬─► US5
                      │        │        └─► US4
                      │        ├─► US3
                      │        ├─► US6
                      │        └─► US7 (usa US2/US3 si existen)
                      └─► spikes S-1/S-3 ─► US2
```

### Within Each User Story

- Los tests se escriben primero y DEBEN fallar (principio IV).
- Tipos → servicios del núcleo → persistencia y red → controladores y vistas de UI → integración en
  `tolocha-app`.
- Cada historia se cierra con su checkpoint de quickstart.md.

### Parallel Opportunities

- Setup: T003–T006 y T008–T010 en paralelo tras T001–T002.
- Foundational: spikes T012–T014 en paralelo con T011; tests T015, T018, T022, T025 y T027 en
  paralelo; UI base T029–T032, T034 y T035 en paralelo; T037–T039 en paralelo.
- US1: todos los tests T040–T046 en paralelo; T051, T052 y T053 en paralelo con T047–T050.
- US2: tests T065–T068 en paralelo; T071 y T074 en paralelo con T069–T070.
- US3, US4 y US6 pueden avanzar en paralelo tras US1 si hay varias personas.

---

## Parallel Example: User Story 1

```bash
# Tests de US1 a la vez (deben fallar):
Task: "Create dirty fixtures in crates/tolocha-core/tests/fixtures/"
Task: "Write failing parser tests in crates/tolocha-core/tests/m3u_parser.rs"
Task: "Write failing incremental tests in crates/tolocha-core/tests/m3u_incremental.rs"
Task: "Write failing ChannelKey tests in crates/tolocha-core/tests/identity.rs"
Task: "Write failing snapshot tests in crates/tolocha-store/tests/snapshot.rs"

# Infraestructura independiente de US1 a la vez:
Task: "Implement snapshot persistence in crates/tolocha-store/src/snapshot.rs"
Task: "Implement UreqFetcher in crates/tolocha-net/src/lib.rs"
Task: "Implement SecretStore backends in crates/tolocha-store/src/secrets.rs"
```

## Parallel Example: User Story 2

```bash
Task: "Write failing Navigator tests in crates/tolocha-core/tests/navigator.rs"
Task: "Write failing Session tests in crates/tolocha-core/tests/playback.rs"
Task: "Write failing LogoCache tests in crates/tolocha-store/tests/logos.rs"
Task: "Define PlayerEngine and FakeEngine in crates/tolocha-player/src/lib.rs"
```

---

## Implementation Strategy

### MVP First

1. Phase 1 (Setup) y Phase 2 (Foundational, incluidos los spikes).
2. Phase 3 (US1): **parar y validar** Q1–Q3. Ya es demostrable: añadir y explorar listas.
3. Phase 4 (US2): **parar y validar** Q5, Q8–Q10. Primer producto utilizable (ver canales).
4. Phase 5 (US3): validar Q7. Las tres P1 completan el MVP mínimo entregable.

### Incremental Delivery

5. US4 → US5 → US6 (P2), validando cada una con su escenario.
6. US7 (P3).
7. Phase 10: privacidad, presupuestos de extremo a extremo, empaquetado y validación completa
   (T120) antes de publicar la 0.1.0.

---

## Notes

- [P] = archivos distintos y sin dependencias pendientes.
- Las citas `data-model.md Entity.field` remiten a la definición canónica de cada restricción; no se
  repiten aquí.
- Commit por tarea o grupo lógico con Conventional Commits en inglés; cada PR referencia
  `specs/001-iptv-player-mvp/spec.md`.
- Si un spike falla, se para y se actualizan research.md y plan.md antes de continuar con US2.

## Trasladado a la especificación 002

El MVP se cierra con la versión 0.1.0 (pre-release, 2026-12-21) implementada. Lo que exige
hardware real o una clave de firma pasa a `specs/002-android-tv-hardening`: T012 (S-2), T013 (S-3),
T120, la descarga HTTPS y el almacén de claves en Android, la firma de la versión (el AAB queda fuera). ARM de 32 bits se descarta.

**Estado en la especificación 002** (2026-12-21): el almacén de claves de Android, la verificación de
HTTPS (rechazo explícito de certificados no válidos) y la firma del APK de lanzamiento (parte de T014
y T117) están hechos y verificados en el emulador. T012 (S-2) tiene ya el código para medirlo
(`--video-sync`, `--display-fps`) y T013 (S-3) y T120 esperan las medidas en la caja y las cuatro
plataformas; se siguen en `specs/002-android-tv-hardening/tasks.md`.
