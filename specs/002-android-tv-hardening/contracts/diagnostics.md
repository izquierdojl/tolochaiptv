# Contrato: opciones de diagnóstico

Opciones para medir y comparar. Están apagadas por defecto y solo escriben en el registro local
(stderr en escritorio, logcat con la etiqueta `TolochaIPTV` en Android). Nunca envían nada por red
ni registran URLs con credenciales (se usa `RedactedUrl`).

## Cómo se pasan

| Plataforma | Forma |
|---|---|
| Linux, Windows | argumentos de línea de órdenes: `tolochaiptv --bench-zap 10` |
| Android | extra de texto del intent: `adb shell am start -S -n io.github.izquierdojl.tolochaiptv/.TolochaActivity --es tolocha.args "--bench-zap 10"` |

En Android el texto del extra se divide por espacios y pasa por el mismo analizador que en
escritorio. Las opciones solo de desarrollo (`--snapshot`, `--screen`, `--play`…) siguen limitadas a
construcciones de depuración. Una opción desconocida se registra como aviso y se ignora: no impide
arrancar.

## Opciones

| Opción | Existe desde | Qué registra |
|---|---|---|
| `--verbose` | 0.1.0 | nivel de registro `debug` |
| `--fps` | 0.1.0 | fotogramas por segundo de la interfaz en pantalla; con vídeo, además la línea `sync` cada 10 s |
| `--bench-startup` | 0.1.0 | tiempo hasta la primera imagen con la lista y memoria en reposo (JSON, y sale) |
| `--bench-zap [CANAL]` | 0.1.0 | 20 cambios de canal desde ese canal: tiempo hasta el primer fotograma de cada uno, mediana y máximo (JSON, y sale) |
| `--mem` | 0.2.0 | cada 5 s, `RssAnon` y `VmRSS` de `/proc/self/status` y el máximo de `RssAnon`; solo Linux y Android |
| `--video-sync MODO` | 0.2.0 | fija `video-sync` de mpv: `audio` (por defecto) o `display-resample` |

### Formato de las líneas

Una línea por medida. Los informes de `--bench-startup` y `--bench-zap` son los del MVP (una línea
de JSON), que ahora además se registran con el prefijo `bench`, para poder leerlos en logcat:

```text
bench {"visible_ms":612,"rss_mb":301,"private_mb":143}
bench {"zaps":20,"failed":0,"median_ms":910,"max_ms":1320,"first_frame_ms":[…]}
mem rss_anon_kb=143212 vm_rss_kb=301880 max_rss_anon_kb=150004
sync drops=0 delayed=2 mistimed=14 vsync_jitter=0.012 display_fps=50.00 mode=display-resample
```

`--fps` muestra además los fotogramas por segundo de la interfaz en pantalla, como en el MVP.
En logcat: `adb logcat -s TolochaIPTV`.

Los nombres de campo son estables dentro de una versión menor; si cambian, se anota en el
CHANGELOG.
