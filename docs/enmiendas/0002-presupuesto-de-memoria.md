# Enmienda 0002 — Presupuesto de memoria

- **Versión de la constitución**: 1.1.0 → 1.2.0 (MINOR: se redefine una métrica y se amplía su
  límite; lo que cumplía antes sigue cumpliendo)
- **Fecha**: 2026-12-21
- **Estado**: aprobada por el responsable del proyecto.

## Motivación

El principio I fijaba "memoria en reposo < 120 MB" sin decir qué se cuenta. La medida habitual
(RSS) incluye el driver gráfico y las bibliotecas compartidas del sistema, que la aplicación no
controla: con un solo canal ya son 173 MB, unos 70 MB de `libLLVM` y `libgallium`.

Medidas en Linux x86_64 (`specs/001-iptv-player-mvp/validation.md`), 50.000 canales:

| Caso | Memoria propia | RSS |
|---|---|---|
| En reposo, con GPU | 136 MB | 267 MB |
| En reposo, en CI (renderizado por software) | ≈ 160 MB | ≈ 290 MB |
| Reproduciendo 1080p, con GPU | 238 MB | 389 MB |

## Cambio

- Los presupuestos de memoria del principio I pasan a medir la **memoria propia** del proceso
  (anónima residente, `RssAnon` en Linux), sin el driver gráfico ni las bibliotecas compartidas.
- En reposo: de 120 MB a **180 MB**.
- Reproduciendo 1080p: se mantiene en **250 MB**.

El RSS se sigue informando y no puede empeorar más de un 10 %.

## Alternativas descartadas

- **Mantener 120 MB y optimizar**: ni siquiera la memoria propia en reposo cabe con 50.000
  canales, y no había garantía de alcanzarlo.
- **Subir el límite sobre el RSS**: dependería del driver de cada equipo.

## Impacto

- `specs/001-iptv-player-mvp/`: SC-007, restricciones del plan, T114, escenario Q4 y
  `validation.md`.
- `tools/bench_gate.py`: superar el presupuesto en reposo pasa de aviso a fallo.
- El presupuesto reproduciendo 1080p no se comprueba en CI; se mide a mano.
- El margen en 1080p es estrecho (12 MB) y en TV box Android está sin medir.
