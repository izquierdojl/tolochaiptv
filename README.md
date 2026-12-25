# TolochaIPTV

Reproductor IPTV nativo y ligero, escrito en Rust. Abre tus listas M3U y reproduce sus canales con
ratón, teclado, pantalla táctil o mando a distancia.

TolochaIPTV es solo un reproductor: **no incluye, sugiere ni distribuye canales ni listas**.

> Hay paquetes para Linux, Windows y Android (APK firmado, solo para dispositivos
> de 64 bits) en la [página de versiones](https://github.com/izquierdojl/tolochaiptv/releases).

## Qué hace

- Listas M3U por URL o desde un archivo, varias a la vez, con actualización manual, al arrancar o
  diaria.
- Grupos, favoritos, vistos recientemente y búsqueda que tolera erratas y acentos.
- Retroceso y pausa de hasta un minuto, lista de canales sobre el vídeo, y pistas de audio y subtítulos.
- Zapping, salto por número de canal y reconexión automática.
- Películas y series de las listas (mkv, mp4, avi…) con barra de desplazamiento, continuación donde se
  dejaron, marca de vistas y paso al siguiente episodio.
- Logotipos de canal con caché en disco.
- Funciona sin conexión con la última copia guardada de cada lista.
- Guía de programación (XMLTV): programa actual, programación de cada canal y parrilla.
- Datos compartidos entre tus dispositivos por tu propia red: listas, favoritos, historial y
  posiciones de los vídeos. Desactivado de entrada.
- Copia de seguridad en un archivo protegido con contraseña, para recuperar o trasladar la
  configuración.
- Interfaz en español y en inglés.

## Instalación

Descarga el paquete de tu sistema de la
[página de versiones](https://github.com/izquierdojl/tolochaiptv/releases): AppImage, Flatpak, `.deb`
o `.rpm` para Linux, `.msi` para Windows y APK para Android ([guía](docs/android.md)).

Para compilarlo hace falta Rust (la versión la fija
`rust-toolchain.toml`) y libmpv 0.38 o posterior. En Debian 13 o derivadas:

```sh
sudo apt install build-essential pkg-config clang cmake libmpv-dev libfontconfig1-dev \
  libxkbcommon-dev libdbus-1-dev libwayland-dev libegl-dev libgl-dev
git clone https://github.com/izquierdojl/tolochaiptv.git
cd tolochaiptv
cargo run --release -p tolocha-app
```

El programa compilado queda en `target/release/tolochaiptv`.

Las recetas de los paquetes (AppImage, Flatpak, `.deb`, `.rpm` y `.msi`) están en
[`platform/`](platform/). En Fedora, el `libmpv` de los repositorios oficiales no trae todos los
códecs; para H.264 y HEVC hace falta FFmpeg de RPM Fusion.

## Uso

Al abrirlo por primera vez, pulsa **Añadir lista** e indica la dirección o el archivo. El manejo
completo está en [docs/uso.md](docs/uso.md).

| Para | Teclado | Ratón / táctil | Mando |
|---|---|---|---|
| Moverse | Flechas, Tab | Clic o toque | Cruceta |
| Abrir o reproducir | Enter | Clic o toque | OK |
| Volver | Esc, Retroceso | Botón «Volver», botón lateral | Atrás |
| Menú del canal | Menú, Mayús+F10 | Botón «⋮», clic derecho, pulsación larga | Menú, OK mantenido |
| Buscar | `/`, Ctrl+F | Botón «Buscar» | Buscar, o el botón de la barra |
| Favorito | B | Estrella del canal | Menú del canal |
| Listas / Ajustes | L / S | Botones de la barra | Botones de la barra |
| Cambiar de canal | Flechas arriba y abajo, RePág, AvPág | Rueda, botones del panel | Arriba, abajo, CH+ y CH− |
| Número de canal | 0–9 | Teclado en pantalla (botón «123») | Teclado en pantalla |
| Pantalla completa | F, F11 | Doble clic, botón del panel | — |
| Retroceder / avanzar | Flechas izquierda y derecha | Botones del panel | Izquierda y derecha |
| Pausa | Espacio | Botón del panel | Reproducir/Pausa |
| Barra de un vídeo | `↑` o `↓` | Pulsar o arrastrar la barra | Arriba o abajo |
| Vídeo desde el principio | Inicio | Botón del panel | Botón del panel |
| Silencio | M | Botón del panel | Botón del panel |
| Lista sobre el vídeo | C | Botón «Canales» | Botón «Canales» |
| Audio / subtítulos | A / S | Botones del panel | Botones del panel |
| Información | I | Botón del panel | Información |

## Privacidad

- Sin telemetría ni analítica.
- Solo se conecta a lo que tú pides: tus listas, sus logotipos y los canales que reproduces, y las
  actualizaciones que hayas activado.
- La guía de programación solo se descarga si la activas en una lista, desde la dirección que esa
  lista declara o la que tú escribas. Se guarda en tu dispositivo y su dirección se protege como la de
  la lista.
- La comprobación de versiones nuevas consulta `api.github.com` solo cuando pulsas «Buscar
  actualizaciones» o si activas el aviso (desactivado de entrada). La petición no lleva ningún dato ni
  identificador tuyo: solo el `User-Agent` `TolochaIPTV/<versión>`.
- Las direcciones con credenciales se guardan en el almacén seguro del sistema. Si no hay ninguno,
  en un archivo que solo tu usuario puede leer, y la aplicación te avisa.
- Compartir entre dispositivos está desactivado de entrada: sin activarlo no se abre ningún puerto ni
  se busca nada. Activado, los dispositivos que unas con un código se hablan **solo por tu red local**,
  cifrados, con las direcciones de las listas (credenciales incluidas) y lo que has visto. Usa el
  puerto 47853 (UDP y TCP): si tienes cortafuegos, permítelo en todos los equipos
  ([cómo hacerlo](docs/uso.md#compartir-entre-dispositivos)).
  El cifrado usa las bibliotecas `snow` y `spake2`, que no han pasado una auditoría formal.
- La copia de seguridad va cifrada con la contraseña que elijas; sin ella no se puede recuperar.
- Las credenciales no se escriben en los registros.

## Desarrollo

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

El proyecto sigue el ciclo de [Spec Kit](https://github.com/github/spec-kit): la especificación, el
plan y las tareas están en [`specs/001-iptv-player-mvp/`](specs/001-iptv-player-mvp/), y los
principios en [`.specify/memory/constitution.md`](.specify/memory/constitution.md).

## Licencia

[GPL-3.0-or-later](LICENSE).
