# Bug Assessment: en Android vertical se cortan botones

- **Slug**: android-portrait-layout
- **Created**: 2026-12-23
- **Source**: pasted text
- **Verdict**: valid
- **Severity**: medium

## Report (verbatim or summarized)

> En Android, el unico defecto es que el modo vertical no se ve bien, se esconden botones y se
> estropea el layout. Creo que simplemente debemos forzar el modo horizontal y listo

## Symptom

En un móvil en vertical hay botones cortados fuera de la pantalla, sin forma de desplazarse hasta
ellos. Deberían verse todos.

## Reproduction

Reproducido con el código actual de `dev` (3a196e7) en el emulador (Android 37, 411×914 dp, interfaz
en inglés):

1. Abrir la app en vertical con una lista: «Settings» queda cortado en la barra superior.
2. Entrar en «Playlists»: «Delete» queda fuera de la fila de la lista.

Al girar a horizontal (914×411 dp):

| Pantalla | Horizontal |
|---|---|
| Grupos y canales, listas, ajustes | Bien |
| Reproductor: panel e información | Todo visible; la información tapa parte del panel |
| Grupos con 640×360 dp (móvil pequeño) | Bien |
| **Formulario de lista, sin teclado** | **«Referer» cortado; «Cancel» y «Save» fuera de pantalla** |
| **Formulario de lista, con teclado** | **El teclado tapa también el campo de la dirección** |

El formulario en vertical sí se ve completo, incluso con el teclado abierto. En una tableta simulada
en vertical (600×960 dp) la barra superior cabe entera.

## Suspected Code Paths

- `platform/android/app/src/main/AndroidManifest.xml:19` — la actividad no fija orientación.
- `crates/tolocha-ui/ui/components/top_bar.slint:18` — emblema, título y tres botones en una fila que
  ni se reduce ni se desplaza.
- `crates/tolocha-ui/ui/views/playlists.slint` — los cuatro botones de cada lista, igual.
- `crates/tolocha-ui/ui/views/playlist_form.slint:108` — `VerticalLayout` sin desplazamiento, más alto
  que un móvil en horizontal.
- `crates/tolocha-ui/ui/app.slint:49` — `min-height: 480px`; un móvil en horizontal tiene unos 360-411.

## Root Cause Hypothesis

Confianza: **alta**. Las filas de botones necesitan más de los 411 dp de ancho disponibles. El
formulario tiene el problema equivalente en altura, y ya falla hoy al girar el móvil.

## Proposed Remediation

**Preferred**: forzar horizontal, como propone el usuario, y arreglar a la vez el formulario. Las dos
partes van juntas: solo con la primera, en un móvil no se vería lo que se escribe ni se podría tocar
«Save», y añadir una lista es lo primero que hace un usuario nuevo.

1. `android:screenOrientation="sensorLandscape"` en `TolochaActivity`: horizontal en ambos sentidos.
2. Poner el formulario dentro de un `Flickable` que reste la altura del teclado y mantenga visible el
   campo o botón con foco, también al moverse con el mando.

**Alternativas**:
- Mantener el vertical y arreglar solo la barra superior y la fila de listas (por ejemplo, botones más
  compactos o en dos líneas). Conserva el uso con una mano y la disposición compacta de FR-041, pero no
  arregla el formulario en horizontal y exige revisar más pantallas en vertical.
- Forzar horizontal solo en el reproductor. Es lo habitual en apps de vídeo, pero requiere llamadas a
  Android desde Rust y también arreglar el vertical.

**Files likely to change**:
- `platform/android/app/src/main/AndroidManifest.xml`
- `crates/tolocha-ui/ui/views/playlist_form.slint`
- `docs/identidad-visual.md` («Disposiciones») y `specs/001-iptv-player-mvp/quickstart.md` (Q19), que
  hoy describen el móvil en vertical
- `CHANGELOG.md`

**Tests to add or update**:
- Si se puede sin ventana, con 914×411 px: cada campo y botón del formulario queda visible al enfocarlo.
- En el emulador: con el móvil en vertical la app sigue horizontal; añadir una lista solo con el dedo,
  con el teclado abierto; repetir con 640×360 dp.

## Risks & Considerations

- **Tabletas**: con `targetSdk = 36`, Android 16 o posterior ignora `screenOrientation` en pantallas de
  600 dp o más de ancho mínimo
  (https://developer.android.com/about/versions/16/behavior-changes-16). Seguirán girando a vertical.
  La barra superior cabe ahí, así que no se recomienda la excepción temporal
  `PROPERTY_COMPAT_ALLOW_RESTRICTED_RESIZABILITY`, que deja de valer con API 37.
- El código de la disposición compacta sigue siendo necesario: ventanas estrechas de escritorio,
  tabletas en vertical y móviles de menos de 840 dp de ancho en horizontal.
- El formulario es común: hay que comprobar que no cambia en escritorio ni en TV.
- No comprobado: pantalla de bienvenida, búsqueda, diálogos y teclado numérico en horizontal, los
  textos en español, el vertical de tableta fuera de la pantalla de grupos y un móvil real.

## Open Questions

- Ninguna que bloquee el arreglo.
