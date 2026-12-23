# Bug Fix: icono de la aplicación en la ventana

- **Slug**: windows-title-icon
- **Fixed**: 2026-12-23
- **Assessment**: ./assessment.md
- **Status**: applied

## Summary

`AppWindow` define ahora `icon` con el emblema. Sin él, Slint no pasaba ningún icono a winit y Windows
no mostraba nada en la barra de título (FR-053).

## Changes

| File | Change | Notes |
|------|--------|-------|
| `crates/tolocha-ui/ui/app.slint` | modified | `icon` y la propiedad de solo lectura `icon-width` para la prueba |
| `crates/tolocha-ui/tests/window_icon.rs` | added test | Sin ventana |
| `CHANGELOG.md` | modified | «Fixed» en «Unreleased» |

## Tests Added or Updated

- `crates/tolocha-ui/tests/window_icon.rs::the_window_has_an_icon` — la ventana tiene un icono que se
  puede cargar. Falla sin la línea `icon:` y pasa con ella.

## Local Verification

- `cargo test --workspace` → 504 pruebas pasadas, ninguna fallida.
- `cargo clippy --workspace --all-targets -- -D warnings` → correcto.
- `cargo fmt --all --check` → correcto.
- Linux con X11 (`env -u WAYLAND_DISPLAY`): la ventana publica `_NET_WM_ICON` de 64×64 con el emblema.
  Reducido a 16 px se reconoce, pero se ve borroso.
- **Windows: sin probar.**

## Deviations from Assessment

La prueba necesita la propiedad `icon-width` en `AppWindow`, porque Slint no permite leer el icono
desde Rust. Por lo demás, como estaba propuesto.

## Follow-ups

- Comprobar en Windows la barra de título, la barra de tareas y Alt+Tab.
- Si a 16 px no convence, dibujar una variante simplificada del emblema para tamaños pequeños.
- El `.exe` sigue sin icono incrustado (se ve genérico en el Explorador). Es un defecto aparte.
