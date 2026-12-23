# Contrato: guía XMLTV

## Origen

- Cabecera de la lista: `#EXTM3U x-tvg-url="…"` o `url-tvg="…"`, sin distinguir mayúsculas. Con varias separadas por comas, la
  primera. Solo `http` y `https`.
- Descarga con el User-Agent y el Referer de la lista.
- Sin comprimir o en gzip, reconocido por el contenido. XZ y ZIP se rechazan con «Formato de guía no admitido».

## Elementos

| Elemento | Uso |
|---|---|
| `channel@id`, `display-name` | Asociación; todos los nombres cuentan |
| `programme@channel`, `@start` | Obligatorios; sin ellos se descarta el programa |
| `programme@stop` | Opcional (véase el modelo de datos) |
| `title` | Obligatorio. Con varios idiomas: el de la interfaz, y si no, el primero |
| `sub-title`, `desc`, `category` | Opcionales, con la misma regla de idioma |
| `episode-num` | `xmltv_ns` y `onscreen` |
| Los demás | Se ignoran |

Fechas: `AAAAMMDDhhmm[ss] [±hhmm]`. Sin zona, UTC.

## Tolerancia

- Un programa no válido se descarta y la carga sigue.
- Un XML que se corta o se estropea: se aprovecha lo leído si hay al menos un programa válido; el resultado lo indica.
- Sin `<tv>` en los primeros 64 KB, no es una guía (`NotAGuide`).
- Ninguna entrada puede provocar un pánico. Límites en R-57, sobre lo que se guarda tras filtrar; al superarlos, `TooLarge` y se
  conserva lo anterior.

## Resultados

`Ok { canales, programas, descartados }`, `Unreachable`, `HttpStatus`, `Certificate`, `NotAGuide`, `UnsupportedFormat`, `TooLarge`,
`NoMatch` (ningún canal coincide), `NoSpace`.
