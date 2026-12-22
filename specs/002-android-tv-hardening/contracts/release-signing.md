# Contrato: firma del APK de lanzamiento

## Secretos del repositorio (GitHub → Settings → Secrets and variables → Actions)

| Secreto | Contenido |
|---|---|
| `ANDROID_KEYSTORE_BASE64` | el archivo `.jks` o `.p12` codificado en base64 (`base64 -w0 tolocha.jks`) |
| `ANDROID_KEYSTORE_PASSWORD` | contraseña del almacén de claves |
| `ANDROID_KEY_ALIAS` | alias de la clave |
| `ANDROID_KEY_PASSWORD` | contraseña de la clave |

Los cuatro los crea el usuario. Ninguno se guarda en el repositorio ni en archivos versionados.

## Variables que lee Gradle

`TOLOCHA_KEYSTORE` (ruta al archivo decodificado), `TOLOCHA_KEYSTORE_PASSWORD`,
`TOLOCHA_KEY_ALIAS` y `TOLOCHA_KEY_PASSWORD`. Localmente se pueden exportar a mano para construir
un APK firmado con `platform/android/scripts/build-apk.sh --release`.

## Comportamiento

| Situación | Resultado |
|---|---|
| Etiqueta `v*` en `main` con los cuatro secretos | `assembleRelease` firmado; se adjunta `TolochaIPTV-<versión>.apk` a la release |
| Pull request, fork o ejecución sin secretos | `assembleDebug` como en 0.1.0; artefacto `TolochaIPTV-debug.apk`; el job termina con éxito |
| Secretos presentes pero incorrectos | el job falla con el error de Gradle; ninguna línea del registro contiene las contraseñas ni el contenido del almacén |

- El archivo decodificado vive en `$RUNNER_TEMP` y se borra en un paso `if: always()`.
- El APK de lanzamiento no es depurable (`debuggable false`) y su `versionCode` es
  `MAJOR*10000 + MINOR*100 + PATCH` de la versión de Cargo, así que cada versión publicada es
  mayor que la anterior.
- Verificación: `apksigner verify --print-certs` muestra el certificado del proyecto y la huella se
  publica en las notas de la versión para que quien instale pueda comprobarla.
