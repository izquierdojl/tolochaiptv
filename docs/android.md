# TolochaIPTV en Android y Android TV

## Requisitos

- **Android 8.0 o posterior** y un dispositivo de **64 bits**: ARM de 64 bits (`arm64-v8a`, casi todos
  los móviles, tabletas y cajas actuales) o x86_64 (el emulador).
- Los dispositivos de **32 bits no se admiten**. Algunas cajas Android TV tienen un procesador de
  64 bits pero un sistema de 32 bits, y tampoco sirven.

Para comprobar la caja o el móvil, con la depuración USB o por red activada:

```bash
adb shell getprop ro.product.cpu.abilist
```

Si en la lista aparece `arm64-v8a`, es compatible. Si solo aparecen `armeabi-v7a` o `armeabi`, no.

## Instalar

1. Descarga `TolochaIPTV-<versión>.apk` de la página de la versión en GitHub.
2. Cópialo al dispositivo e instálalo (en Android TV, con un explorador de archivos; hay que
   permitir instalar aplicaciones de orígenes desconocidos para ese explorador), o desde el
   ordenador: `adb install TolochaIPTV-<versión>.apk`.
3. Para comprobar que el APK es el del proyecto, compara la huella del certificado con la que figura
   en las notas de la versión:

   ```bash
   apksigner verify --print-certs TolochaIPTV-<versión>.apk
   ```

Las versiones de prueba anteriores a la primera con firma del proyecto (la 0.1.0) están firmadas
con una clave de depuración distinta en cada compilación. **No se pueden actualizar encima**:
hay que desinstalarlas primero, y al hacerlo se borran las listas y los ajustes de esa instalación.
A partir de la primera versión firmada con la clave del proyecto, cada versión se instala sobre la
anterior conservando los datos.

## Actualizar desde la aplicación

En **Ajustes, Acerca de TolochaIPTV**, pulsa **Buscar actualizaciones** y, si hay versión nueva,
**Actualizar**. La aplicación descarga el APK, comprueba su tamaño y su huella, que está firmado con la
misma clave que el instalado y que es más reciente, y lo entrega al instalador de Android, que pide tu
confirmación. Los datos se conservan.

- La primera vez hay que permitir que TolochaIPTV instale aplicaciones; la propia página abre ese ajuste.
  Algunos televisores no tienen esa pantalla y abren la de seguridad.
- Hace falta libre el doble del tamaño del APK.
- Si la descarga se corta, empieza de nuevo. El archivo se borra al terminar, al cancelar y al arrancar.
- Una instalación de depuración o firmada con otra clave no se puede actualizar así.

Permisos que pide la aplicación: acceso a internet y `REQUEST_INSTALL_PACKAGES` (instalar la versión
nueva cuando tú lo pides) y `CHANGE_WIFI_MULTICAST_STATE` (encontrar tus otros dispositivos al
compartir).

Mientras compartes o buscas un dispositivo, la aplicación pide al wifi que deje pasar los anuncios de
la red, lo que gasta algo de batería; lo suelta al pasar a segundo plano, momento en que también se
cierra la conexión con los demás.

## Credenciales

Las direcciones con usuario, contraseña o token se guardan cifradas con una clave del Android
Keystore, que no sale del dispositivo. Nunca se escriben en claro en el almacenamiento de la
aplicación ni en los registros. Al actualizar desde una versión que las guardaba en un archivo
privado, se pasan solas al Keystore y el archivo se borra.

Al desinstalar la aplicación o borrar sus datos, Android elimina también las credenciales.

## Listas por HTTPS

La aplicación comprueba el certificado del servidor con las autoridades de confianza que lleva
incluidas (las de Mozilla), que se actualizan con cada versión. Si el certificado no es válido
(caducado, de otro servidor, autofirmado o de una autoridad que no es de confianza), la aplicación lo
explica y **no se puede continuar de todos modos**: no hay excepciones por lista ni ajuste global.
Si tu servidor usa un certificado propio, instala uno válido (por ejemplo, de Let's Encrypt) o sirve
la lista por HTTP dentro de tu red.

## Mando a distancia

Con el mando funcionan las flechas, OK y Atrás en todas las pantallas. Las teclas de canal
(Canal+ y Canal−, o Anterior y Siguiente) cambian de canal durante la reproducción; Buscar abre la
búsqueda y Info o Menú abren el menú del canal.

## Diagnóstico y medidas

Las mismas opciones del escritorio se pasan a Android en el extra `tolocha.args` del intent, y los
resultados salen por `logcat` con la etiqueta `TolochaIPTV`:

```bash
adb shell am start -S -n io.github.izquierdojl.tolochaiptv/.TolochaActivity \
  --es tolocha.args "'--mem --fps'"
adb logcat -s TolochaIPTV
```

Las opciones están descritas en `specs/002-android-tv-hardening/contracts/diagnostics.md`. Las
líneas no incluyen direcciones de listas ni credenciales.

## Para quien publica versiones

La construcción firmada necesita cuatro secretos en el repositorio de GitHub (Settings → Secrets and
variables → Actions): `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS` y
`ANDROID_KEY_PASSWORD`. Se crean una sola vez:

```bash
keytool -genkeypair -v -keystore tolocha.jks -alias tolocha -keyalg RSA -keysize 4096 \
  -validity 10000
base64 -w0 tolocha.jks     # el resultado va en ANDROID_KEYSTORE_BASE64
```

**Guarda el archivo `.jks` y las contraseñas fuera del repositorio y haz copia de seguridad:** si se
pierden, no se podrá publicar ninguna actualización que se instale sobre las anteriores. Sin los
secretos, o en un pull request, el flujo genera el APK de depuración y termina igualmente en verde.
