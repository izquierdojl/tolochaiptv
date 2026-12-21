# Contrato: gramática M3U/M3U8 aceptada (`tolocha-core::m3u`)

El parser es **tolerante**: nunca devuelve error por una entrada concreta ni entra en pánico con
ninguna secuencia de bytes (principio IV). Solo rechaza la lista completa en los casos de
"Rechazo global".

## Entrada

- Flujo de bytes leído por bloques (el parser es incremental: se alimenta mientras se descarga).
- Codificación: UTF-8 (con o sin BOM). Si una línea no es UTF-8 válido se decodifica como
  Windows-1252; los bytes irrecuperables se sustituyen por `U+FFFD` sin descartar la entrada.
- Fin de línea: `\n`, `\r\n` o `\r`. Líneas vacías y espacios iniciales/finales se ignoran.
- Límite por línea: 64 KiB; una línea más larga se trunca y la entrada en curso se cuenta como
  ignorada.

## Gramática (informal, por líneas)

```text
playlist   := header? (entry | directive | comment | blank)*
header     := "#EXTM3U" attrs?              ; atributos de cabecera (p. ej. url-tvg) se ignoran
entry      := extinf (option | extgrp | comment | blank)* url
extinf     := "#EXTINF:" duration attrs? "," title
duration   := entero con signo (habitualmente -1 o 0); se ignora; si falta, la línea sigue valiendo
attrs      := (key "=" value)*               ; separados por espacios
key        := [A-Za-z0-9_-]+                  ; sin distinguir mayúsculas
value      := '"' cualquier-cosa-sin-comilla '"' | "'" … "'" | token-sin-espacios
title      := resto de la línea tras la primera coma que no esté dentro de comillas
option     := "#EXTVLCOPT:" key "=" value     ; http-user-agent, http-referrer (otros se ignoran)
extgrp     := "#EXTGRP:" nombre               ; grupo si no hay group-title
url        := línea que no empieza por "#"
directive  := "#EXT-X-…" | "#KODIPROP:…" | otros "#EXT…"   ; se ignoran
```

## Atributos reconocidos

| Atributo | Campo | Notas |
|---|---|---|
| `tvg-id` | `tvg_id` | |
| `tvg-name` | respaldo de `name` | Solo si el título está vacío |
| `tvg-logo` / `logo` | `logo` | Solo URLs `http(s)` |
| `group-title` | `group` | Tiene prioridad sobre `#EXTGRP` |
| `tvg-chno` / `channel-number` | `number` | Entero positivo |
| `http-user-agent` / `user-agent` | `user_agent` | `#EXTVLCOPT` tiene prioridad |
| `http-referrer` / `referer` / `referrer` | `referrer` | Ídem |

Atributos desconocidos: se ignoran. Atributos mal formados (comillas sin cerrar, `=` sin clave): se
recupera hasta el siguiente espacio o fin de línea y se continúa; la entrada **no** se descarta si
título y URL son válidos.

## Reglas de entrada

- Una entrada es válida si tiene URL con esquema y título no vacío (tras recortar, o `tvg-name`).
- `#EXTINF` sin URL antes del siguiente `#EXTINF` o del fin → entrada ignorada (`skipped += 1`).
- URL sin `#EXTINF` previo → canal con título derivado de la URL (último segmento de ruta,
  decodificado), en el grupo sin nombre.
- Grupo sin nombre: `group-title` ausente o vacío y sin `#EXTGRP`. El núcleo lo guarda con nombre
  vacío (`Group::is_ungrouped`); la interfaz muestra la etiqueta traducida ("Sin grupo" / "No
  group").
- Esquemas: `http`, `https` → `protocol` se deduce (`.m3u8` → `Hls`, `.ts` → `MpegTs`, resto
  `Http`). `rtmp`, `rtsp`, `udp`, `rtp`, `mms` y otros → `Unsupported(esquema)`: el canal se carga
  pero no se reproduce (FR-022a).
- Duplicados (mismo título y URL en el mismo grupo): se conserva el primero (`duplicates += 1`).

## Rechazo global

| Condición | `LoadError` |
|---|---|
| Los primeros 4 KiB no contienen `#EXTM3U` ni `#EXTINF` y parecen HTML (`<html`, `<!doctype`) o binarios (≥ 10 % de bytes de control) | `NotM3u` |
| Fin del flujo con 0 entradas válidas | `Empty` |

Una lista **maestra HLS** (`#EXT-X-STREAM-INF` sin `#EXTINF`) se trata como `NotM3u` con el
detalle "parece un stream, no una lista de canales".

## Salida

`PlaylistSnapshot` (ver [data-model.md](../data-model.md)) y `LoadOutcome::Ok { channels,
skipped, duplicates }`.

## Fixtures obligatorios (`crates/tolocha-core/tests/fixtures/`)

`basic.m3u`, `bom_crlf.m3u`, `latin1.m3u`, `mixed_encoding.m3u`, `unquoted_attrs.m3u`,
`unclosed_quotes.m3u`, `comma_in_attrs.m3u`, `extvlcopt.m3u`, `extgrp.m3u`,
`missing_urls.m3u`, `duplicates.m3u`, `empty_groups.m3u`, `unsupported_schemes.m3u`,
`no_header.m3u`, `html_page.m3u`, `hls_master.m3u8`, `empty.m3u`, `huge_50k.m3u` (generado de forma
determinista por un script, no versionado) y una muestra anonimizada de listas reales.
