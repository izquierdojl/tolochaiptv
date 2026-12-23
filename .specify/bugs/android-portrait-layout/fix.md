# Bug Fix: Android solo en horizontal y formulario de lista desplazable

- **Slug**: android-portrait-layout
- **Fixed**: 2026-12-23
- **Assessment**: ./assessment.md
- **Status**: applied

## Summary

La actividad de Android se fija en horizontal (`sensorLandscape`), y el formulario de lista se desplaza
cuando no cabe y descuenta la altura del teclado.

## Changes

| File | Change | Notes |
|------|--------|-------|
| `platform/android/app/src/main/AndroidManifest.xml` | modified | `screenOrientation="sensorLandscape"` |
| `crates/tolocha-ui/ui/views/playlist_form.slint` | modified | `Flickable` que termina donde empieza el teclado |
| `crates/tolocha-ui/ui/app.slint` | modified | Pasa la altura del teclado a `FormBridge.keyboard-height` |
| `crates/tolocha-ui/build.rs` | modified | Información de depuración solo en compilaciones `debug`, para la prueba |
| `crates/tolocha-ui/tests/form_scroll.rs` | added test | 914×411 y 640×360, con y sin teclado |
| `docs/identidad-visual.md`, `specs/001-iptv-player-mvp/quickstart.md`, `CHANGELOG.md` | modified | Solo horizontal en Android |

## Tests Added or Updated

- `crates/tolocha-ui/tests/form_scroll.rs::the_focused_field_or_button_is_visible` — el campo o botón
  con foco queda visible. Con el formulario anterior fallaba («Save» en 478..526 con 411 de alto).

## Local Verification

- `cargo test --workspace` → 505 pruebas pasadas, ninguna fallida.
- `cargo clippy --workspace --all-targets -- -D warnings` y `cargo fmt --all --check` → correctos.
- `build-apk.sh x86_64` (depuración) → correcto.
- Emulador Android 37 (móvil, inglés):
  - Con el dispositivo en vertical y al girarlo, la app se mantiene en horizontal.
  - Bienvenida completa; añadir una lista con el dedo y el teclado abierto: se ve la dirección, se llega
    a «Save» desplazando y la lista se guarda.
  - A 640×360 dp, avanzando con Intro, cada campo queda con su etiqueta sobre el teclado.

## Deviations from Assessment

- El desplazamiento hasta un campo de texto lo hace Slint, que ya lo trae; el código propio solo se ocupa
  de los botones. Hacer las dos cosas sacaba el campo de la pantalla.
- Hizo falta tocar `app.slint` (la altura del teclado solo se puede leer en `Window`) y `build.rs`.
- La prueba sin ventana no puede abrir un teclado real: el caso «se abre sobre un campo ya enfocado»
  solo está comprobado en el emulador.

## Follow-ups

- Probar en un móvil real, y el formulario en escritorio y con mando en la TV box.
- Sin comprobar en horizontal: búsqueda, diálogos, teclado numérico y textos en español.
- Las tabletas con Android 16 o posterior siguen girando a vertical (ver el assessment).
- Con el formulario desplazable, al navegar hacia arriba la etiqueta de un campo puede quedar fuera.
