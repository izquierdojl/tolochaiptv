---

description: "Lista de tareas de la especificación 002: endurecimiento y validación en Android TV"
---

# Tasks: Endurecimiento y validación en Android TV

**Input**: Documentos de diseño en `specs/002-android-tv-hardening/`

**Prerequisites**: [plan.md](./plan.md), [spec.md](./spec.md), [research.md](./research.md),
[data-model.md](./data-model.md), [contracts/](./contracts/), [quickstart.md](./quickstart.md)

**Tests**: OBLIGATORIOS en la migración de secretos y en el mapeo de errores TLS (constitución,
principio IV, y plan.md). Se escriben primero y DEBEN fallar antes de implementar. El resto es
validación manual documentada en `validation.md`.

**Organization**: Tareas agrupadas por historia de usuario. Las tareas de "validar en hardware"
las ejecuta el usuario (caja, Windows, Wayland, pantallas de 50/60 Hz, secretos de GitHub); el
agente prepara el código, los guiones y el informe, y las marca cuando hay resultado anotado.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Puede ejecutarse en paralelo (archivos distintos, sin dependencias pendientes)
- **[Story]**: Historia de usuario (US1…US6)
- Las rutas son relativas a la raíz del repositorio (estructura de [plan.md](./plan.md#source-code-repository-root))
- Las historias de usuario son: US1 caja Android TV, US2 credenciales, US3 HTTPS, US4 APK firmado,
  US5 validación multiplataforma, US6 sincronización con la pantalla

---

## Phase 1: Setup (infraestructura compartida)

**Purpose**: Dependencias y esqueleto del informe.

- [X] T001 Add Android-only dependencies `android-native-keyring-store` 2.0 and `android_logger` 0.15 under `[target.'cfg(target_os = "android")'.dependencies]` in `crates/tolocha-app/Cargo.toml`, and check `cargo deny check` still passes (licenses, no duplicate `jni` in `Cargo.lock`) (research R-21, R-25)
- [X] T002 [P] Create `specs/002-android-tv-hardening/validation.md` with the report skeleton per device and version (fields of data-model.md "Informe de validación": dispositivo, versión, batería, medidas, guía, paridad, incidencias)
- [X] T003 [P] Create `scripts/make-battery.sh` generating the test battery B01–B05, `bateria.m3u` and `huge_50k.m3u` with FFmpeg and `gen_fixture` as in quickstart.md section 1 (no third-party content, FR-019)

---

## Phase 2: Foundational (prerrequisitos bloqueantes)

**Purpose**: Diagnósticos en Android (logcat, argumentos por intent, `--mem`), necesarios para medir en US1, verificar US2 y comparar en US6.

**CRITICAL**: Ninguna medida en la caja puede empezar hasta completar esta fase.

- [X] T004 [P] Write failing unit tests for the `--mem` reader (parses `RssAnon` and `VmRSS` from sample `/proc/self/status` text, tracks the maximum, formats the `mem rss_anon_kb=… vm_rss_kb=… max_rss_anon_kb=…` line) in `crates/tolocha-app/src/diagnostics.rs` (`#[cfg(test)]`) (contracts/diagnostics.md)
- [X] T005 [P] Write failing unit tests for `--video-sync MODO` and `--mem` parsing and for splitting the Android `tolocha.args` text by spaces (unknown option logs a warning and is ignored) in `crates/tolocha-app/src/lib.rs` (`#[cfg(test)]`)
- [X] T006 Implement `--mem` (every 5 s, Linux and Android only; not offered on Windows) in `crates/tolocha-app/src/diagnostics.rs` and wire it into the existing `Args`/`parse_args` in `crates/tolocha-app/src/lib.rs` (depends on T004, T005)
- [X] T007 Add the `--video-sync MODO` option (`audio` default, `display-resample`) to `parse_args` and pass it to the player in `crates/tolocha-app/src/lib.rs` (depends on T005)
- [X] T008 Implement `intent_args()` in `crates/tolocha-app/src/platform/android.rs`: read the string extra `tolocha.args` from `getIntent()` with safe `jni` APIs reusing the `JavaVM` and activity already held by the module (no new `unsafe`, no `unwrap`/`expect`); return the split arguments
- [X] T009 Make `android_main` in `crates/tolocha-app/src/lib.rs` initialise `android_logger` (tag `TolochaIPTV`) and feed `intent_args()` to the same `parse_args` as desktop (depends on T001, T006, T008)
- [X] T010 Verify on the x86_64 emulator that `adb shell am start -S -n io.github.izquierdojl.tolochaiptv/.TolochaActivity --es tolocha.args "--mem --fps"` prints `mem …` and `fps ui=…` lines in `adb logcat -s TolochaIPTV`, and that no line contains a URL with credentials (`RedactedUrl`) (depends on T009)

**Checkpoint**: Las opciones de diagnóstico funcionan en Android; empiezan las historias.

---

## Phase 3: User Story 1 - Ver la televisión en una caja Android TV real (Priority: P1) 🎯 MVP

**Goal**: Medir y dejar registrado cómo se comporta el MVP en una caja de 2 GB con mando; garantizar que un formato sin decodificación por hardware no cierra la app ni deja pantalla negra.

**Independent Test**: Con la caja y la batería, seguir quickstart.md sección 2 y rellenar su sección en `validation.md`.

- [X] T011 [US1] Review in `crates/tolocha-player/src/mpv/` and `crates/tolocha-app/src/app/player.rs` what happens when mpv cannot initialise a hardware decoder (`hwdec` failure): ensure the fallback to software decoding is enabled (`hwdec=mediacodec,auto` or equivalent) and that an unplayable format surfaces a playback error message (FR-004) instead of a black screen or a crash; add a unit test with the fake engine in `crates/tolocha-player/src/fake.rs` for the error path
- [X] T012 [US1] Log the decoder actually used (`hwdec-current`) once playback starts, at `debug` level, in `crates/tolocha-player/src/mpv/` so the battery results can state hardware or software (FR-001)
- [ ] T013 [US1] On the device: build and install the APK, run `scripts/make-battery.sh`, add `bateria.m3u` and `huge_50k.m3u`, and measure startup, UI fluidity, memory (idle, 30 min at 1080p), channel change and the battery B01–B05 following quickstart.md section 2; record every result with device model, Android version and app version in `specs/002-android-tv-hardening/validation.md` (FR-001, FR-002, FR-003, FR-005) (depends on T010, T011, T012; ejecuta el usuario)
- [ ] T014 [US1] Open an issue for every target missed in T013 (SC-003, SC-004 do not block); memory above 180 MB idle or 250 MB at 1080p blocks closing this specification (FR-005b, SC-002); list in `validation.md` the formats not decoded by hardware and how they behave (SC-001) (depends on T013)

**Checkpoint**: La caja tiene informe de medidas y comportamiento ante formatos no soportados.

---

## Phase 4: User Story 2 - Credenciales guardadas de forma segura en Android (Priority: P1)

**Goal**: Credenciales en Android Keystore y migración automática y segura del archivo `secrets.json` al almacén del sistema en todas las plataformas.

**Independent Test**: Guardar una lista con credenciales, comprobar que no hay rastro en claro (quickstart.md sección 3) y que la actualización mantiene la lista.

### Tests for User Story 2 (escribir primero, deben fallar)

- [X] T015 [P] [US2] Add migration tests with a fake `keyring-core` credential store in `crates/tolocha-store/tests/secrets_migration.rs`: empty file, several entries, failure in the middle (file kept intact, nothing lost or duplicated, failure count logged without values), retry on next open succeeds, and idempotence; cite `data-model.md` `Credencial protegida.clave`/`valor`/`backend` and the states of the migration
- [X] T016 [P] [US2] Add tests for the transitional behaviour in `crates/tolocha-store/tests/secrets_migration.rs`: while the file remains, `get` queries the system first and then the file; `put` and `delete` act on the system and also remove the file entry (data-model.md, estado `Migrando`)
- [X] T017 [P] [US2] Add a test that a secret-store failure when saving a credential returns an error and never writes the secret in clear without warning (FR-008) in `crates/tolocha-core/tests/library_add.rs`

### Implementation for User Story 2

- [X] T018 [US2] Implement `migrate_file_to_system()` (write, read back, compare, delete the file only when all entries match) and call it from `open_secret_store` when the system probe succeeds and `secrets.json` exists, in `crates/tolocha-store/src/secrets.rs`; the `SecretUrl` must never reach `Display` or logs (R-24) (depends on T015, T016)
- [X] T019 [US2] Implement the transitional `get`/`put`/`delete` lookup (system, then file) while the file remains, in `crates/tolocha-store/src/secrets.rs` (depends on T018)
- [X] T020 [US2] Make `keyring_store()` in `crates/tolocha-app/src/platform/android.rs` return `android_native_keyring_store::Store::new()` as the `CredentialStore` (no new `unsafe`) and keep the file fallback with the existing warning in `crates/tolocha-core/src/library.rs` when the probe fails (depends on T001)
- [X] T021 [US2] Verify in the emulator quickstart.md section 3 steps 1–3 (no clear credential in `run-as … ls -R`/`grep`, no `secrets.json`, `adb logcat -d | grep -c clave` = 0) and record it in `validation.md` (SC-005) (depends on T018, T020)
- [ ] T022 [US2] Verify the migration in the emulator with two local builds signed with the same debug key (0.1.0-like then new) and on desktop from a profile with `secrets.json` to one with an available keyring; record the results (SC-006) (depends on T018, T020; el usuario en la caja)

**Checkpoint**: Credenciales protegidas y migración probada.

---

## Phase 5: User Story 3 - Listas por HTTPS en Android (Priority: P1)

**Goal**: HTTPS estricto que distingue los fallos de certificado de los de red, con mensaje claro y sin excepciones.

**Independent Test**: Añadir listas con certificado válido, caducado, autofirmado y de nombre incorrecto, y una redirección HTTP a HTTPS (quickstart.md sección 4).

### Tests for User Story 3 (escribir primero, deben fallar)

- [X] T023 [P] [US3] Add unit tests of `map_error` building `rustls::Error::InvalidCertificate(…)` (expired, not yet valid, unknown issuer, name mismatch, other) both direct and wrapped in `ureq::Error::Io`, and non-certificate TLS errors mapped to `Unreachable`, in `crates/tolocha-net/src/lib.rs` (`#[cfg(test)]`) or `crates/tolocha-net/tests/fetch.rs` (R-23)
- [X] T024 [P] [US3] Add tests that `FetchError::Certificate(_)` becomes the matching `LoadError` variant, is stored and read back by the snapshot/state mapping, and leaves the previous snapshot untouched, in `crates/tolocha-core/tests/refresh.rs` and `crates/tolocha-store/tests/playlists.rs`
- [X] T025 [P] [US3] Add a test that the playlist-form error messages for the certificate variants are distinct from the network ones, contain the "no permite continuar" sentence and never include the URL, in `crates/tolocha-ui/tests/playlist_form.rs`

### Implementation for User Story 3

- [X] T026 [P] [US3] Add `CertificateProblem {Expired, UnknownIssuer, NameMismatch, Other}` and `FetchError::Certificate(CertificateProblem)` in `crates/tolocha-core/src/ports.rs` (data-model.md `FetchError::Certificate`)
- [X] T027 [US3] Add the matching `LoadError::Certificate(CertificateProblem)` in `crates/tolocha-core/src/model.rs`, map it in `fetch_error` of `crates/tolocha-core/src/library.rs` and in the string codec (`certificate:expired`, …) of `crates/tolocha-store/src/store.rs`, keeping compatibility with stored states (depends on T026)
- [X] T028 [US3] Implement the `rustls::Error::InvalidCertificate` mapping and the "unsupported secure connection" `Unreachable` case in `map_error` in `crates/tolocha-net/src/lib.rs`; keep verification strict with no exceptions and `webpki-roots` on Android (R-22) (depends on T023, T026)
- [X] T029 [US3] Show the certificate messages (es/en) in `crates/tolocha-ui/src/present.rs` and `crates/tolocha-ui/src/controllers/playlist_form.rs` and add them to `crates/tolocha-ui/i18n/es/LC_MESSAGES/tolocha-ui.po` and `crates/tolocha-ui/i18n/en/LC_MESSAGES/tolocha-ui.po`; no option to continue anyway (depends on T025, T027)
- [ ] T030 [US3] Verify on the emulator and on the box quickstart.md section 4 (valid certificate, HTTP to HTTPS redirect, expired / self-signed / wrong name) and record timing versus desktop (±20 %, SC-007) in `validation.md` (depends on T028, T029; el usuario en la caja)

**Checkpoint**: HTTPS verificado y fallos de certificado explicados.

---

## Phase 6: User Story 4 - Versión de lanzamiento firmada para Android (Priority: P2)

**Goal**: APK de lanzamiento firmado con la clave del proyecto, actualizable, sin filtrar la clave y con degradación a depuración sin secretos.

**Independent Test**: quickstart.md sección 5.

- [X] T031 [US4] Add `signingConfigs.release` reading `TOLOCHA_KEYSTORE`, `TOLOCHA_KEYSTORE_PASSWORD`, `TOLOCHA_KEY_ALIAS`, `TOLOCHA_KEY_PASSWORD`, a non-debuggable `release` build type, and `versionCode` derived from the Cargo version (`MAJOR*10000 + MINOR*100 + PATCH`) in `platform/android/app/build.gradle.kts` (R-28, contracts/release-signing.md)
- [X] T032 [US4] Add the `--release` option to `platform/android/scripts/build-apk.sh` (`assembleRelease` when the four variables are exported, `assembleDebug` otherwise; never echo the variables) (depends on T031)
- [X] T033 [P] [US4] Update `.github/workflows/android.yml` with the optional signing secrets, decode `ANDROID_KEYSTORE_BASE64` into `$RUNNER_TEMP`, delete it in a final `if: always()` step, and fall back to `assembleDebug` without secrets so PRs and forks pass (FR-012) (depends on T032)
- [X] T034 [P] [US4] Update `.github/workflows/release.yml` to pass the secrets to the Android job, attach `TolochaIPTV-<versión>.apk`, and publish the certificate fingerprint (`apksigner verify --print-certs`) in the release notes (depends on T033)
- [X] T035 [P] [US4] Create `docs/android.md`: 64-bit only (ARM 64-bit and x86_64) and how to check it with `adb shell getprop ro.product.cpu.abilist`, installation of the APK, going from debug to release (uninstall and reinstall, data lost), the 0.1.0 key note, TLS roots updated with each release (R-22), and a link from `docs/uso.md` (FR-013, SC-009)
- [X] T036 [US4] Verify locally with a test keystore: `build-apk.sh --release` signed, `apksigner verify --print-certs`, install clean and then an update with a higher version keeps lists and settings; check that no log line contains passwords or the keystore (SC-008) (depends on T032)
- [X] T037 [US4] With the four secrets created by the user, run the release workflow and the PR workflow, confirm the signed APK and the green debug build, and review the job logs for key material (SC-008) (depends on T033, T034; el usuario crea los secretos)

**Checkpoint**: APK firmado publicable.

---

## Phase 7: User Story 5 - Validar el MVP en todas las plataformas (Priority: P2)

**Goal**: Guía rápida del MVP (secciones 1 a 5) y matriz de paridad completas en las cuatro plataformas.

**Independent Test**: Seguir `specs/001-iptv-player-mvp/quickstart.md` en cada plataforma y rellenar su fila.

- [ ] T038 [P] [US5] Run sections 1–5 of `specs/001-iptv-player-mvp/quickstart.md` on Linux X11 and record each scenario in `specs/002-android-tv-hardening/validation.md`
- [ ] T039 [P] [US5] Run the same sections on Linux Wayland (`XDG_SESSION_TYPE=wayland`) and record them (el usuario)
- [ ] T040 [P] [US5] Run the same sections on Windows with the `.msi` (install, add a list, play a channel with picture and sound, FR-016) and record them (el usuario)
- [ ] T041 [P] [US5] Run the same sections on the Android TV box with the remote control and record them (el usuario; depends on T013)
- [ ] T042 [US5] Complete the input parity matrix (mouse/touch, keyboard, remote) in `validation.md` checking every cell, and open an issue for every failure (FR-015, SC-010) (depends on T038, T039, T040, T041)

**Checkpoint**: SC-010 cubierto.

---

## Phase 8: User Story 6 - Decidir la sincronización del vídeo con la pantalla (Priority: P3)

**Goal**: Decisión respaldada por mediciones de 30 minutos en 50 y 60 Hz.

**Independent Test**: quickstart.md sección 7.

- [X] T043 [US6] In `crates/tolocha-player/src/mpv/` and `crates/tolocha-app/src/app/player.rs`, apply the `video-sync` mode from `--video-sync`, pass the display refresh rate as `override-display-fps` (Slint/winit on desktop, `Display.getRefreshRate()` through JNI in `crates/tolocha-app/src/platform/android.rs`) and log `sync drops=… delayed=… mistimed=… vsync_jitter=… display_fps=… mode=…` every 10 s with `--fps` (R-27, contracts/diagnostics.md) (depends on T007)
- [X] T044 [P] [US6] Add a unit test for the `sync …` line formatting and for unknown `--video-sync` values being rejected in `crates/tolocha-player/src/lib.rs` (`#[cfg(test)]`) (write before T043)
- [ ] T045 [US6] Measure 30 min for each of 25/50/60 fps on 50 Hz and 60 Hz displays, with `audio` and `display-resample`, and record the last `sync` line of each in `validation.md` (FR-017) (depends on T043; el usuario con las pantallas)
- [ ] T046 [US6] Record the decision (adopt or not, and under what conditions) in `specs/002-android-tv-hardening/research.md` as R-27 resolution and, if adopted, set the default in `crates/tolocha-app/src/app/player.rs` (SC-011) (depends on T045)

**Checkpoint**: Decisión documentada.

---

## Phase 9: Polish y cierre

**Purpose**: Puertas automáticas y documentación.

- [X] T047 [P] Run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `cargo deny check`, and `cargo ndk … clippy` for `aarch64-linux-android` and `x86_64-linux-android`
- [X] T048 [P] Update `CHANGELOG.md` (Unreleased: Android Keystore, secrets migration, certificate errors, `--mem`, `--video-sync`, logcat, release signing, 64-bit only) and `docs/uso.md` with the diagnostic options; note the diagnostic option names are stable within a minor version
- [X] T049 [P] Update `specs/001-iptv-player-mvp/tasks.md` marking T012, T013, T120 and the HTTPS, keystore and signed-package parts of T014 and T117 as carried over and completed by 002
- [ ] T050 Check the closing criteria of quickstart.md: reports for the box and the four platforms, memory below the constitution limits, signed APK published and verified, R-27 decided; open issues remain for non-blocking misses (depends on T014, T037, T042, T046)
- [X] T051 Check privacy (FR-018, FR-019): `validation.md` and logs contain no playlist URLs or credentials, and no telemetry or connections not started by the user were added

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: sin dependencias.
- **Foundational (Phase 2)**: depende de T001; BLOQUEA las medidas de US1 y la comparación de US6.
- **US1 (Phase 3)**: depende de Phase 2. Es la historia MVP.
- **US2 (Phase 4)**: T015–T019 no dependen de la Phase 2; T020 depende de T001; la verificación T021 necesita T010 (logcat).
- **US3 (Phase 5)**: independiente de las demás hasta la verificación T030.
- **US4 (Phase 6)**: independiente; T037 necesita los secretos del usuario.
- **US5 (Phase 7)**: T041 necesita US1; T042 necesita las cuatro plataformas. Idealmente después de US2 y US3, para validar la versión nueva.
- **US6 (Phase 8)**: depende de T007 y de la Phase 2.
- **Polish (Phase 9)**: tras las historias deseadas.

### Within Each User Story

- Los tests se escriben primero y deben fallar.
- Puerto (`tolocha-core`) antes que adaptador (`tolocha-net`, `tolocha-store`) y que interfaz (`tolocha-ui`).
- Código antes que verificación en hardware.

### Parallel Opportunities

- T002 y T003; T004 y T005.
- US2 (T015–T017), US3 (T023–T025) y US4 (T031–T035) se pueden desarrollar en paralelo: tocan crates y ficheros distintos.
- T038–T041 en paralelo (plataformas distintas).
- T047, T048 y T049.

## Parallel Example: User Story 3

```bash
Task: "Tests de map_error con errores de rustls en crates/tolocha-net/tests/fetch.rs"           # T023
Task: "Tests del mapeo a LoadError en crates/tolocha-core/tests/refresh.rs"                      # T024
Task: "Test de mensajes distintos en crates/tolocha-ui/tests/playlist_form.rs"                   # T025
Task: "FetchError::Certificate y CertificateProblem en crates/tolocha-core/src/ports.rs"         # T026
```

## Implementation Strategy

### MVP primero (US1)

1. Setup y Foundational (diagnósticos en Android).
2. US1: medir la caja; si la memoria supera los límites, corregir antes de seguir (bloquea).
3. Validar y registrar.

### Entrega incremental

1. US2 y US3 (seguridad, P1): código con TDD, verificación en emulador y caja.
2. US4: APK firmado, en cuanto el usuario cree los secretos.
3. US5: validación multiplataforma sobre la versión nueva.
4. US6: spike de sincronización; decisión registrada.
5. Cierre con Phase 9 y versión 0.2.0 según `docs/ramas-y-versiones.md`.

## Notes

- [P] = archivos distintos y sin dependencias pendientes.
- Las tareas marcadas "el usuario" necesitan hardware, pantallas o secretos que aporta él.
- Commit tras cada tarea o grupo lógico en `dev`; `main` solo para versiones.

## Cierre (2026-12-22)

El usuario da la especificación por cerrada tras varias horas de uso del APK en un móvil y en un
televisor Android, y de la aplicación en Linux, con un funcionamiento correcto. Lo que siga se
planteará como refinamiento en especificaciones nuevas.

Las tareas que quedan sin marcar **no se han hecho o no hay registro de ellas**: medidas en la caja
(T013, T014), incluida la memoria, que la constitución fija en menos de 180 MB en reposo y 250 MB a
1080p; restos de T022 y T030; guía rápida por plataforma y matriz de entrada (T038 a T042; Windows y
Wayland sin constancia); medidas y decisión de `video-sync` (T045, T046; se mantiene `audio`), y la
revisión de criterios de cierre (T050). Sin las medidas de memoria no se publica «Android TV
validado».

