# Bug Fix: el canal ya no se queda en «Cargando…»

- **Slug**: channel-stuck-loading
- **Fixed**: 2026-12-22
- **Assessment**: ./assessment.md
- **Status**: applied

## Summary

El motor identifica cada fichero por el `playlist_entry_id` de mpv en lugar de contar las cargas,
así que las cargas descartadas y las listas anidadas ya no lo dejan sordo.

## Changes

| File | Change | Notes |
|------|--------|-------|
| `crates/tolocha-player/src/mpv/ffi.rs` | added | `loadfile` devuelve el id; lectura de eventos con el id de `START_FILE` |
| `crates/tolocha-player/src/mpv/engine.rs` | modified | `current()` compara ids; usa los eventos de `ffi` |
| `crates/tolocha-player/src/mpv/mod.rs` | modified | declara `ffi` |
| `Cargo.toml`, `crates/tolocha-player/Cargo.toml`, `Cargo.lock` | modified | `libmpv2-sys` como dependencia directa (misma versión 4.0.1) |
| `crates/tolocha-player/tests/mpv_engine.rs` | added tests | tres casos |
| `CHANGELOG.md` | modified | entrada en «Unreleased» |

## Tests Added or Updated

- `a_burst_of_zaps_does_not_silence_the_engine` — tres `play` seguidos y el canal posterior.
- `stopping_at_once_does_not_silence_the_engine` — `play` y `stop` inmediatos.
- `a_nested_playlist_does_not_silence_the_engine` — lista M3U local con un WAV generado.

Las tres fallaban antes del cambio y pasan después.

## Local Verification

- `cargo test -p tolocha-player --features mpv` → correcto; `mpv_engine` repetido 8 veces sin fallos
  (antes del ajuste de estilo de clippy en `ffi.rs`, y una vez más después).
- `cargo test --workspace --all-features` → 315 correctas, 0 fallos (antes del mismo ajuste).
- `cargo clippy --workspace --all-targets --all-features -- -D warnings` → sin avisos.
- `cargo fmt --all --check` → correcto.
- No ejecutado: la interfaz en marcha, compilación de Android y Windows, `cargo deny` (no está
  instalado).

## Deviations from Assessment

- Las llamadas a `libmpv2-sys` están en un módulo nuevo, `ffi.rs`, y no dentro de `engine.rs`,
  para concentrar el `unsafe`.

## Follow-ups

- Probar en la aplicación: cambiar de canal deprisa con la rueda y salir nada más abrir un canal.
- Decidir aparte si los eventos del motor deben llevar el id del canal (ver «Risks» del informe).
