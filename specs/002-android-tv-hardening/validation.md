# Informe de validación de la especificación 002

Un bloque por dispositivo y versión, con el formato del
[modelo de datos](./data-model.md#informe-de-validación-documento). No incluir direcciones de
listas ni credenciales (FR-019). Cada medida que no alcance su objetivo enlaza una incidencia; las
de memoria bloquean (FR-005b).

## Plantilla

### <Dispositivo> — versión <x.y.z> (<commit>)

| Campo | Valor |
|---|---|
| Dispositivo | modelo, sistema y versión, RAM, `ro.product.cpu.abilist`, pantalla y frecuencia |
| Fecha | |

**Medidas** (quickstart, sección 2)

| Medida | Objetivo | Resultado | ¿Bloquea? | Incidencia |
|---|---|---|---|---|
| Arranque hasta lista (mediana de 5) | < 1000 ms | | no | |
| Fluidez con 50.000 canales | 60 fps | | no | |
| Memoria en reposo (`max_rss_anon`) | < 180 MB | | **sí** | |
| Memoria a 1080p, 30 min | < 250 MB, sin crecimiento | | **sí** | |
| Cambio de canal (mediana / p95) | p95 < 1500 ms | | no | |

**Batería de canales**

| Canal | Descodificación (hardware/software) | Reproduce | Primer fotograma | Observaciones |
|---|---|---|---|---|
| B01 H.264 1080p50 TS | | | | |
| B02 HEVC 1080p50 TS | | | | |
| B03 HEVC 10 bits 1080p50 TS | | | | |
| B04 H.264 720p25 HLS | | | | |
| B05 H.264 1080p60 TS | | | | |

**Guía rápida del MVP** (secciones 1–5 de `specs/001-iptv-player-mvp/quickstart.md`)

| Sección | Resultado | Incidencia |
|---|---|---|
| 1 Puertas automáticas | | |
| 2 Spikes | | |
| 3 Ejecutar la aplicación | | |
| 4 Escenarios Q1–Q19 | | |
| 5 Matriz de paridad | | |

**Matriz de paridad de entrada**

| Escenario | Ratón/táctil | Teclado | Mando |
|---|---|---|---|
| Q1 … Q17, Q19 | ☐ | ☐ | ☐ |

**Incidencias**: enlaces.

---

## Resultados

### Emulador Android x86_64 (AVD Medium_Phone_API_37.0) — rama `dev`, 2026-12-21

No es la caja de referencia: sirve para comprobar el comportamiento, no las medidas de rendimiento.

| Tarea | Comprobación | Resultado |
|---|---|---|
| T010 | Extra de intent `--mem --fps --verbose` | Las líneas `mem …` (cada 5 s) y `sync …` (cada 10 s) salen en `adb logcat -s TolochaIPTV`; `rss_anon` en reposo ≈ 55 MB. Ninguna línea con URLs ni credenciales |
| T021 / SC-005 | Lista añadida con `http://usuario:clave@…`; búsqueda de la clave en todo el almacenamiento privado (`run-as … grep -rsl`, con control positivo) y en logcat de la app | Sin coincidencias. No existe `secrets.json`; las credenciales están en `shared_prefs/keyring-default.xml` cifradas (Keystore). Tras reiniciar, la lista se vuelve a descargar: el secreto se lee del Keystore |
| T022 / SC-006 (parte emulador) | `secrets.json` con el formato de la 0.1.0 en el almacenamiento privado y arranque de la app | `secrets.json` desaparece, la entrada pasa al Keystore, sin rastro en claro; el registro dice solo "1 moved, 0 failed". **Falta**: actualizar sobre un APK 0.1.0 real (imposible desde el de CI, firmado con otra clave de depuración) y la prueba en escritorio |
| T030 / SC-007 (parte emulador) | `--add` con una lista pública HTTPS del repositorio, con la misma por `http://` (redirige con 301) y con un servidor `openssl s_server` autofirmado | HTTPS válido: añadida y actualizada (también en las actualizaciones al arrancar). Redirección HTTP → HTTPS: añadida. Autofirmado: rechazado con `the certificate of the server is not valid (UnknownIssuer)`; no se guarda nada. **Falta**: el mensaje en pantalla del formulario (probado con tests, no visto en Android), el tiempo frente a escritorio (±20 %) y los casos caducado / nombre incorrecto contra servidores reales, en la caja |
| T036 / SC-008 | `build-apk.sh --release` con una clave de prueba (fuera del repositorio): firma, `apksigner verify`, instalación limpia y actualización encima con una versión mayor firmada con la misma clave | Firmado con la clave de prueba (`versionCode` 100 → 101); el APK no es depurable (`run-as` lo rechaza). La actualización conserva las 3 listas y la credencial (se vuelve a descargar con el secreto del Keystore). Ninguna línea de la salida de la construcción contiene la contraseña ni el archivo. Sin clave, `--release` avisa y construye el APK de depuración (firmado con `CN=Android Debug`) sin fallar. **No comprobado**: el rechazo de una firma distinta (Android lo rechazó antes por versión menor y no deja forzarlo); lo garantiza el sistema |

| T043 (emulador) | `--video-sync display-resample --fps` por el extra del intent | La tasa de refresco se lee por JNI (`WindowManager.getDefaultDisplay().getRefreshRate()`: 60,00 Hz en el emulador), se pasa a mpv como `override-display-fps` y se registra `display rate for mpv: 60.00 Hz`; la línea `sync …` sale cada 10 s con `mode=display-resample`. En escritorio la tasa se da con `--display-fps HZ`. Las medidas de 30 min (T045) quedan para las pantallas reales |
| T037 / SC-008 | `release.yml` lanzado a mano sobre `dev` con los cuatro secretos (clave nueva, sin relación con otras apps) | Los 6 jobs terminan en verde. `TolochaIPTV-0.1.0.apk` (arm64-v8a y x86_64) lleva el certificado `CN=TolochaIPTV`, SHA-256 `b0be5d2586b43f9129a85f6e08aee194b221fc0d088d33985adfc9ef8939ac40`, igual que el de la clave creada. Ningún log de los jobs contiene la contraseña ni el `.jks` en base64 (con controles positivos); el paso que borra el `.jks` se ejecuta. **Pendiente**: que una PR a `main` construya el APK de depuración sin leer la clave (se verá en la PR de la 0.2.0) |
| Uso general (usuario, 2026-12-22) | Varias horas con el APK en móvil y televisor Android, y con la aplicación en Linux | Funcionamiento correcto. Sin medidas de memoria, fotogramas, arranque ni zapping |
