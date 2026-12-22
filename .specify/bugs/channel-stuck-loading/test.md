# Bug Verification: «Cargando…» no desaparece y el canal se corta a los 10 segundos

- **Slug**: channel-stuck-loading
- **Tested**: 2026-12-22
- **Assessment**: ./assessment.md
- **Fix**: ./fix.md
- **Result**: verified

## Summary

El fallo ya no se reproduce con el motor real ni en la prueba manual de cambios rápidos en Linux, y
no se han visto regresiones. Probado sobre `dev` en `6b3e2b0`.

## Checks Performed

| Check | Command / Action | Result | Notes |
|-------|------------------|--------|-------|
| Reproducción con el motor | programa temporal de la evaluación (`MpvEngine` sin ventana, servidor HTTP local) | pass | Ráfagas, `play`+`stop`, servidor lento y M3U anidada: siempre llega `FirstFrame` |
| Separación entre cambios | mismo programa, 0 a 16 ms, 6 intentos por caso | pass | 0 fallos en los 16 casos |
| Prueba manual en la app | `cargo run --release -p tolocha-app`, cambios rápidos con canales reales | pass | El último canal de cada ráfaga dio imagen o error; el usuario confirma que en pantalla todo fue bien |
| Pruebas nuevas | `cargo test --workspace --all-features` | pass | Las tres de `mpv_engine.rs`; fallaban antes del cambio |
| Regresión | `cargo test --workspace --all-features` | pass | 315 correctas, 0 fallos |
| Lint | `cargo clippy --workspace --all-targets --all-features -- -D warnings` | pass | Sin avisos |
| Formato | `cargo fmt --all --check` | pass | |
| Android y Windows | — | not-run | No se han compilado ni probado |
| `cargo deny` | — | not-run | No está instalado |

## Output Excerpts

```text
[3 zaps every 0ms] later channel 1: FirstFrame 25ms
[play+stop at once] later channel 1: FirstFrame 9ms
[nested m3u] later channel 1: FirstFrame 33ms
current still opening, 2 zaps 0us apart: broken 0/6
passed=315 failed=0
```

## Residual Risks

- Salir del reproductor nada más abrir un canal y abrir una URL que devuelve otra M3U no se han
  confirmado en la interfaz; están cubiertos por el programa de reproducción y las pruebas.
- Android y Windows comparten el código, pero no se han probado.
- En la prueba manual hubo canales con `Raw(-13)` (mpv no pudo cargar la emisión). Es un error de
  carga que la app muestra como fallo, distinto de este.
- Un canal que tarde más de 10 segundos en dar imagen se seguirá cortando (FR-019); se han visto
  arranques de hasta 7,2 s.
- Los eventos del motor siguen sin indicar su canal (ver «Risks» de la evaluación).

## Recommendation

Cerrar el fallo: verificado en Linux. La compilación de Android y Windows quedará comprobada con los
workflows del pull request de la próxima versión.
