# Bug Assessment: la ventana de Windows no muestra el icono de la aplicación

- **Slug**: windows-title-icon
- **Created**: 2026-12-23
- **Source**: pasted text
- **Verdict**: valid
- **Severity**: low

## Report (verbatim or summarized)

> En la aplicación de windows no se visualiza el icono de la aplicación en la esquina superior
> izquierda de la ventana

## Symptom

La barra de título de la ventana no lleva el emblema de TolochaIPTV. FR-053 (specs/001) exige usarlo
como icono de la aplicación en todas las plataformas.

## Reproduction

1. Instalar el MSI 0.4.0 en Windows y abrir la aplicación.
2. Mirar la esquina superior izquierda de la ventana.

No se ha reproducido aquí (el equipo es Linux). La causa se ha comprobado en el código de la app, de
Slint 1.19.1 y de winit 0.30.13.

## Suspected Code Paths

- `crates/tolocha-ui/ui/app.slint:41` — `AppWindow` define `title` pero no `icon`.
- `i-slint-backend-winit-1.19.1/winitwindowadapter.rs:716` — Slint pasa a winit el icono de esa
  propiedad; vacía, no pasa ninguno.
- `winit-0.30.13/src/platform_impl/windows/window.rs:1417` — la clase de ventana se registra con
  `hIcon: 0` y `hIconSm: 0`: no hay icono de reserva.
- `crates/tolocha-app/` — no tiene `build.rs` ni recursos de Windows: el `.exe` tampoco lleva icono.
- `platform/windows/tolochaiptv.wxs:9` — `tolochaiptv.ico` solo se usa en el instalador, en el acceso
  directo del menú Inicio y en la lista de programas.

## Root Cause Hypothesis

Confianza: **alta**. Nadie asigna un icono a la ventana: el `.ico` solo está en el instalador.

## Proposed Remediation

**Preferred**: añadir `icon: @image-url("../../../assets/branding/emblem.svg");` a `AppWindow`. El
SVG ya está incluido en el binario (barra superior y bienvenida) y Slint lo dibuja a 64 px por la
escala de pantalla. Es una línea, sin dependencias. También puede afectar al icono de la ventana en
Linux con X11.

**Alternativas**:
- Incrustar `tolochaiptv.ico` en el `.exe` con un `build.rs`. No arregla por sí solo la barra de
  título, porque winit no usa ese recurso, pero daría icono al `.exe` en el Explorador. Es un defecto
  distinto, no comunicado, y añade una dependencia de compilación.

**Files likely to change**:
- `crates/tolocha-ui/ui/app.slint`
- `CHANGELOG.md`

**Tests to add or update**:
- Si se puede sin ventana, comprobar que `AppWindow` tiene un icono no vacío.
- Comprobación manual en Windows: barra de título, barra de tareas y Alt+Tab.

## Risks & Considerations

- El emblema tiene mucho detalle: Windows lo reduce a unos 16 px y puede verse poco nítido.
- La validación final solo puede hacerse en Windows.

## Open Questions

- Ninguna que bloquee el arreglo.
