# Quickstart: validación del MVP de TolochaIPTV

Guía para comprobar de extremo a extremo que el MVP cumple la especificación. Remite a
[data-model.md](./data-model.md), [contracts/](./contracts/) y [research.md](./research.md) en
lugar de repetirlos.

## Requisitos previos

| Para | Necesitas |
|---|---|
| Todo | Rust 1.100.1 (lo instala `rust-toolchain.toml`), `cargo-deny`, `cargo-llvm-cov` |
| Linux | libmpv ≥ 0.38 con cabeceras (`libmpv-dev`/`mpv-libs-devel`), Mesa/EGL, `pkg-config` |
| Fuzzing | toolchain nightly y `cargo-fuzz` |
| Android | SDK y NDK r30, `cargo-ndk` 4.1, JDK 17, `rustup target add aarch64-linux-android x86_64-linux-android`; libmpv generado por `platform/android/scripts/build-libmpv.sh` |
| Pruebas manuales | Equipo de referencia (mini-PC x86 de gama media y TV box Android de 2 GB), TV de 40" o más, mando D-pad, teclado y ratón |

Listas de prueba: `crates/tolocha-core/tests/fixtures/` (sucias) y `huge_50k.m3u`, generada con
`cargo run -p tolocha-core --example gen_fixture -- 50000 > /tmp/huge_50k.m3u`. Para probar por
URL, sirve los fixtures en local: `python3 -m http.server -d crates/tolocha-core/tests/fixtures 8000`.

## 1. Puertas automáticas (lo mismo que CI)

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo deny check
cargo test --workspace
cargo llvm-cov -p tolocha-core -p tolocha-store --fail-under-lines 85
cargo bench -p tolocha-core -p tolocha-store          # compara con la base en CI (umbral 110 %)
cargo +nightly fuzz run parse_m3u -- -max_total_time=300
```

**Resultado esperado**: todo en verde. Los benchmarks `parse_50k` (< 500 ms), `snapshot_decode_50k`
y `search_query_50k` (< 100 ms) dentro de presupuesto. El fuzzing termina sin fallos.

## 2. Spikes (una vez, al inicio)

Ejecuta los spikes S-1 a S-4 de [research.md](./research.md#spikes-obligatorios-antes-de-construir-encima)
y anota los resultados en `research.md` antes de construir la interfaz de reproducción.

## 3. Ejecutar la aplicación

```bash
cargo run -p tolocha-app --release                      # Linux
cargo run -p tolocha-app --release -- --data-dir /tmp/tolocha-qa   # perfil limpio
# Android (TV box por adb):
platform/android/gradlew -p platform/android installRelease
```

## 4. Escenarios de validación

Cada escenario se repite con **ratón**, **solo teclado** y **mando D-pad** (SC-008). Apunta los
resultados en la matriz de la sección 5.

| # | Escenario | Pasos | Resultado esperado | Cubre |
|---|---|---|---|---|
| Q1 | Primer uso | Perfil limpio → "Añadir lista" → URL de `basic.m3u` → aceptar el nombre propuesto → activar un canal | Canal reproduciéndose en < 1 min sin ayuda | Historia 1, SC-001 |
| Q2 | Lista sucia | Añadir `mixed_encoding.m3u`, `unclosed_quotes.m3u`, `missing_urls.m3u` | Se cargan las válidas; aviso "Se ignoraron N entradas"; nombres legibles | FR-003, SC-009 |
| Q3 | Orígenes inválidos | Añadir `html_page.m3u`, `empty.m3u`, `hls_master.m3u8` y una URL inexistente | Mensajes "Formato no reconocido", "La lista no contiene canales", "parece un stream" y "Sin conexión/no encontrada"; el formulario conserva lo escrito | FR-004 |
| Q4 | Arranque en frío | Con `huge_50k.m3u` cargada: cerrar → `tolocha-app --bench-startup` (×10) | Mediana < 1 s hasta la lista visible; memoria propia en reposo < 180 MB | SC-002, SC-007 |
| Q5 | Zapping | En un grupo con streams HLS y TS estables: `--bench-zap` (20 cambios) y prueba manual con arriba/abajo, Canal+/- y rueda | Mediana < 1,5 s hasta el primer fotograma; panel con canal, grupo y estado | SC-004, FR-015, FR-017 |
| Q6 | Fluidez | Desplazarse rápido por los 50.000 canales y por un grupo grande | 60 fps sin saltos (contador de fps del modo diagnóstico) | SC-006 |
| Q7 | Búsqueda | `/` → "TELEMADRID", "andalucia", "telemafrid"; cambiar el ámbito a "Este grupo" | Resultados en cada pulsación (< 100 ms); la errata aparece tras las exactas; el ámbito se respeta | Historia 3, SC-005 |
| Q8 | Número de canal | Teclear un número existente y otro inexistente | Salta al canal; "Canal no encontrado" sin cambiar | FR-016 |
| Q9 | Fallos de stream | Canal con URL muerta; canal `rtmp://`; cortar la red durante la reproducción | Error a los 10 s con Reintentar y Siguiente; "Formato no soportado" inmediato; "Reconectando…" con 3 intentos (1, 2, 4 s) y error final; la interfaz responde en todo momento | FR-019, FR-020, FR-022a |
| Q10 | Volver | Reproducir el canal 500 de un grupo → Atrás | Lista con el foco en el canal 500 y el desplazamiento conservado | FR-018 |
| Q11 | Favoritos | Marcar 3, reordenar, actualizar la lista con una versión con otras URLs, grupos y sufijos HD | Mismo orden; los desaparecidos aparecen como "No disponible" | Historia 4, SC-010 |
| Q12 | Historial | Reproducir A, B, A → reiniciar | "Vistos recientemente": A, B; "Continuar: A" con una sola acción | Historia 5 |
| Q13 | Varias listas | Dos listas; actualizar una mientras se reproduce; borrar la activa | Sin cortes al actualizar; favoritos e historial separados; al borrar se activa la usada más reciente | Historia 6 |
| Q14 | Sin conexión | Desconectar la red y abrir la aplicación | Lista, logos en caché, favoritos y búsqueda funcionan; sin errores intrusivos | FR-043 |
| Q15 | Ajustes | Idioma → inglés; arranque → último visto; ocultar un grupo; reiniciar | Interfaz en inglés al momento; arranca reproduciendo; el grupo no aparece en navegación, zapping ni búsqueda | Historia 7 |
| Q16 | Privacidad | Añadir `http://user:pass@host/get.php?username=u&password=p`; ver pantallas y registros | Solo la forma redactada en pantalla; `grep -r 'pass' <registros>` sin coincidencias; sin conexiones no solicitadas (`ss -tnp` / registro del cortafuegos) | FR-044, FR-045, SC-011 |
| Q17 | Sin llavero | Linux sin servicio Secret Service (`env -u DBUS_SESSION_BUS_ADDRESS`) → añadir la lista con credenciales | Aviso de riesgo una sola vez; `secrets.json` con permisos `0600` | FR-046, SC-012 |
| Q18 | Identidad y foco a distancia | TV de 40" o más, a 3 m, 5 usuarios | Todos identifican el foco en < 2 s; contraste ≥ 4,5:1 (verificado con los tokens) | FR-049…FR-051, SC-013, SC-014 |
| Q19 | Disposiciones | Redimensionar la ventana de escritorio por debajo y por encima de 840 px; móvil Android girado a vertical (sigue en horizontal) y añadir una lista con el teclado abierto; TV box | Compacta (grupos → canales, Atrás vuelve) en ventana estrecha; el móvil no gira a vertical y todo el formulario es alcanzable; dos columnas en escritorio ancho; escala TV con margen seguro en la TV box; sin pérdida de foco al cambiar | FR-041 |

## 5. Matriz de paridad de entrada (SC-008)

Copia esta tabla en el informe de validación y marca cada celda:

| Escenario | Ratón/táctil | Teclado | D-pad |
|---|---|---|---|
| Q1 … Q17, Q19 | ☐ | ☐ | ☐ |

El MVP se considera validado cuando las puertas de la sección 1 están en verde, los spikes están
documentados, los escenarios Q1–Q19 pasan en Linux (X11 y Wayland) y en la TV box Android, y la
matriz está completa.
