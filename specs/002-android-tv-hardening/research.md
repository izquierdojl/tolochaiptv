# Research: Endurecimiento y validación en Android TV

Decisiones de la Fase 0. La numeración sigue a la del MVP (`specs/001-iptv-player-mvp/research.md`)
para poder citarlas sin ambigüedad.

## R-20. Alcance de plataforma: solo 64 bits

- **Decision**: el APK lleva solo `arm64-v8a` y `x86_64`. No se estudia más `armeabi-v7a`.
- **Rationale**: decisión del usuario (clarificación del 2026-12-21). Además, Skia no publica
  binarios para ARM de 32 bits y los bindings pregenerados de `libmpv2-sys` asumen 64 bits; el
  intento del MVP necesitaba compilar Skia desde el código fuente.
- **Alternatives considered**: compilar Skia y usar `use-bindgen` (coste alto y tiempos de CI
  mucho mayores); renderizador FemtoVG en Android (Slint exige Skia en su backend Android).

## R-21. Almacén seguro en Android: `android-native-keyring-store` 2.0

- **Decision**: `platform::android::keyring_store()` devuelve
  `android_native_keyring_store::Store::new()` como `CredentialStore` de `keyring-core`. El
  resto (`SystemSecretStore`, la sonda de escritura y lectura) no cambia.
- **Rationale**: implementa la misma interfaz `keyring-core` 1 que ya usan Linux (Secret Service)
  y Windows (Credential Manager), así que no hay código de secretos específico de Android. Cifra
  cada valor con AES-GCM usando una clave que no sale de Android Keystore y guarda el resultado en
  un archivo SharedPreferences propio. Funciona desde Android 7 (la app exige 8). Toma el contexto
  de `ndk-context`, que `android-activity` ya inicializa, así que no necesita clase Kotlin ni
  `unsafe` nuevo. Su `jni` 0.21 ya está en `Cargo.lock` por otras dependencias, así que no añade
  duplicados.
- **Alternatives considered**: implementarlo a mano con JNI sobre `KeyStore`/`Cipher` (más código
  `unsafe`-adyacente y sin pruebas propias); `EncryptedSharedPreferences` de Jetpack Security
  (obsoleta, y exigiría dependencias Java y una clase puente); `termux-keyring-store` (archivo con
  clave derivada, no usa el Keystore del sistema).
- **Notas**: al desinstalar o borrar datos, Android elimina tanto las SharedPreferences como la
  clave del Keystore, así que no quedan restos (caso límite de la especificación). La copia de
  seguridad automática de Android debe excluir esas preferencias, porque la clave no viaja en la
  copia. El manifiesto ya tiene `android:allowBackup="false"` desde el MVP; se mantiene.

## R-22. Verificación TLS en Android

- **Decision**: se mantiene `ureq` con rustls y las raíces de `webpki-roots` (Mozilla) en Android,
  sin excepciones ni ajustes. Linux y Windows siguen con `platform-verifier`.
- **Rationale**: la clarificación exige rechazar siempre lo que el sistema no reconoce. Android,
  desde la API 24, no confía por defecto en las autoridades instaladas por el usuario, así que el
  resultado práctico coincide con el del sistema. `rustls-platform-verifier` en Android necesita un
  componente Java empaquetado (artefacto Maven) e inicialización por JNI: más piezas sin ganar
  nada para esta política.
- **Alternatives considered**: `platform-verifier` también en Android (descartado por lo
  anterior); permitir certificados por lista (descartado por la clarificación).
- **Consecuencia**: las raíces se actualizan con cada versión de la aplicación, al actualizar
  `webpki-roots`. Se documenta en `docs/android.md`.

## R-23. Distinguir fallos de certificado

- **Decision**: nuevo `FetchError::Certificate(CertificateProblem)` con
  `CertificateProblem ∈ {Expired, UnknownIssuer, NameMismatch, Other}`. `tolocha-net::map_error`
  convierte `ureq::Error::Rustls(rustls::Error::InvalidCertificate(_))` y los
  `ureq::Error::Io` cuyo error interno es un `rustls::Error` de certificado. Cualquier otro error
  de TLS (versión no soportada, cierre de la negociación) se trata como `Unreachable` con su
  propio texto "el servidor no admite una conexión segura compatible".
- **Rationale**: FR-010 pide un mensaje que explique el motivo y lo distinga de la red. Hoy caen
  en `FetchError::Io` ("error de lectura"), que confunde.
- **Pruebas**: unitarias sobre `map_error` construyendo los errores de rustls (sin red);
  validación manual en el emulador y en la caja contra servidores con certificado caducado,
  autofirmado y de nombre incorrecto.

## R-24. Migración del archivo privado al almacén seguro

- **Decision**: `open_secret_store` llama a `migrate_file_to_system()` cuando la sonda del
  almacén del sistema tiene éxito y existe `secrets.json`. Por cada entrada: escribir en el
  almacén, leerla de vuelta y comparar. Si todas coinciden, se borra el archivo; si alguna falla,
  se conserva el archivo completo, se registra el número de fallos (sin valores) y se reintenta en
  el siguiente arranque. Mientras quede archivo, `get` busca primero en el sistema y después en el
  archivo.
- **Rationale**: FR-007 y SC-006 piden migrar sin intervención y sin dejar copia en claro. Escribir,
  verificar y solo entonces borrar hace la operación idempotente ante cierres a medias (caso
  límite de la especificación). Sirve igual en Linux y Windows cuando el llavero pasa a estar
  disponible después de haber usado el archivo.
- **Alternatives considered**: borrar entrada a entrada (deja el archivo con contenido parcial si
  se corta); migrar en un hilo aparte (innecesario: son decenas de entradas como mucho).
- **Hallazgo sobre la actualización desde 0.1.0 en Android**: el APK de 0.1.0 está firmado con una
  clave de depuración generada en cada ejecución de CI, así que ninguna versión posterior puede
  instalarse encima. El primer APK firmado con la clave del proyecto exige desinstalar, y eso
  borra los datos de la app. La migración se prueba en Android con dos construcciones locales
  firmadas con la misma clave de depuración, y en escritorio con la versión 0.1.0 real. Se
  documenta en `docs/android.md` y en las notas de la versión.

## R-25. Diagnósticos en Android: argumentos por extra del intent y logcat

- **Decision**: la actividad acepta un extra de texto `tolocha.args` con las mismas opciones que la
  línea de órdenes de escritorio (`--fps`, `--bench-startup`, `--bench-zap N`, `--mem`,
  `--video-sync MODO`, `--verbose`). `android_main` lo lee por JNI con `getIntent()` y lo pasa al
  mismo analizador de argumentos. Los registros van a logcat con `android_logger` (etiqueta
  `TolochaIPTV`). Contrato en [contracts/diagnostics.md](./contracts/diagnostics.md).
- **Rationale**: reutiliza las herramientas del MVP sin duplicarlas y sin interfaz nueva. El
  usuario lanza la app con `adb shell am start … --es tolocha.args "--bench-zap 10"`. Sin el extra
  no cambia nada para el usuario normal. Hoy en Android no hay logger y los resultados de las
  medidas se pierden.
- **Alternatives considered**: propiedades del sistema `debug.tolocha.*` (solo valores sueltos,
  menos claro); una pantalla oculta de diagnóstico (más interfaz que mantener y paridad de entrada
  que verificar).

## R-26. Medida de memoria propia: `--mem`

- **Decision**: `--mem` registra cada 5 s `RssAnon` y `VmRSS` de `/proc/self/status`, más el
  máximo observado. Funciona en Linux y Android (en Windows no se ofrece). Como contraste en
  Android, `adb shell dumpsys meminfo io.github.izquierdojl.tolochaiptv` (columna *Private Dirty*
  sin *Graphics*, *GL mtrack* ni *EGL mtrack*).
- **Rationale**: es el mismo criterio que la constitución 1.2.0 (memoria privada, sin drivers
  gráficos ni bibliotecas compartidas) y no necesita una construcción depurable: el APK de
  lanzamiento no permite `run-as` para leer `/proc` desde fuera.

## R-27. Spike de sincronización con la pantalla

- **Decision**: `--video-sync MODO` fija la opción `video-sync` de mpv (`audio` por defecto,
  `display-resample` para el spike). Con `--fps` se registran cada 10 s `frame-drop-count`,
  `vo-delayed-frame-count`, `mistimed-frame-count`, `vsync-jitter` y `estimated-display-fps`. Con
  la API de render de mpv la frecuencia de la pantalla no se conoce sola: la plataforma la pasa
  como `override-display-fps` (Slint/winit en escritorio, `Display.getRefreshRate()` por JNI en
  Android).
- **Rationale**: SC-011 exige una decisión respaldada por mediciones de 30 minutos en 50 y 60 Hz.
  Con estos contadores se compara cada combinación de forma objetiva. Se adoptará por defecto solo
  si reduce los fotogramas mal temporizados sin aumentar las pérdidas ni la memoria.
- **Alternatives considered**: medir a ojo (no repetible); `display-vdrop` (descarta fotogramas en
  lugar de remuestrear el audio, peor para emisiones a 25 fps).

## R-28. Firma del APK de lanzamiento

- **Decision**: `signingConfigs.release` en `app/build.gradle.kts` lee la ruta del almacén de claves
  y las contraseñas de variables de entorno (`TOLOCHA_KEYSTORE`, `TOLOCHA_KEYSTORE_PASSWORD`,
  `TOLOCHA_KEY_ALIAS`, `TOLOCHA_KEY_PASSWORD`). En CI el almacén llega como el secreto
  `ANDROID_KEYSTORE_BASE64`, se decodifica en `$RUNNER_TEMP` y se borra al terminar. Sin esos
  secretos (pull requests, forks) se construye `assembleDebug` como ahora. El APK de lanzamiento
  no es depurable, mantiene `applicationId` y lleva `versionCode` derivado de la versión de Cargo
  (`MAJOR*10000 + MINOR*100 + PATCH`; hoy está fijo a 1), como ya ocurre con `versionName`. Contrato en
  [contracts/release-signing.md](./contracts/release-signing.md).
- **Rationale**: FR-011 y FR-012. Las variables de entorno evitan escribir contraseñas en archivos
  del repositorio y GitHub enmascara los secretos en los registros. `versionCode` creciente es
  necesario para que Android acepte la actualización.
- **Alternatives considered**: Play App Signing (fuera de alcance: solo GitHub); firmar después con
  `apksigner` fuera de Gradle (un paso más y otra herramienta en CI).
- **Nota**: la clave la genera y custodia el usuario (`keytool -genkeypair … -validity 10000`). Si se
  pierde, no se podrán publicar actualizaciones instalables encima.
