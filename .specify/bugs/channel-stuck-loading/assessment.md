# Bug Assessment: «Cargando…» no desaparece y el canal se corta a los 10 segundos

- **Slug**: channel-stuck-loading
- **Created**: 2026-12-22
- **Source**: pasted text
- **Verdict**: valid
- **Severity**: high

## Report (verbatim or summarized)

> Otro problema detectado en Linux, pero supongo que común: a veces al cargar un canal, bien de la
> lista o con un cambio, aparece «cargando...» y no se va, se ve el canal unos segundos y luego
> dice que está bloqueado. Revisa estos flujos para ver por qué suceden y si tienen solución.
> Igual es algo de buffer o de cómo gestiona las cargas.

## Symptom

El canal se ve, pero el aviso «Cargando…» sigue encima. A los 10 segundos la app lo detiene y
muestra un error, aunque la emisión funcionaba. Debería quitar el aviso con la primera imagen y
seguir reproduciendo.

La app no tiene ningún texto con «bloqueado». Se interpreta que es «El canal no arrancó / No llegó
imagen en 10 segundos», que es lo que muestra este fallo.

## Reproduction

1. Abrir un canal.
2. Cambiar de canal varias veces muy seguidas (por ejemplo, con la rueda del ratón), sobre todo
   mientras el anterior aún se está abriendo.
3. El último canal se ve con «Cargando…» y se corta a los 10 segundos.
4. Cualquier canal que se abra después falla igual, normalmente hasta reiniciar la app.

También ocurre al abrir un canal cuya URL devuelve otra lista M3U en vez del vídeo, y al salir del
reproductor justo después de abrir un canal.

Reproducido con un programa temporal que usa el `MpvEngine` real, sin ventana, contra un servidor
HTTP local. No se ha reproducido en la interfaz.

| Escenario previo | Canales abiertos después |
|---|---|
| Un canal tras otro, con normalidad | Llega `FirstFrame` en 24-43 ms |
| 3 cambios sin espera | Nunca llega ningún evento; mpv sí reproduce (`time-pos` 5,0 s) |
| Abrir y detener al instante | Igual: ningún evento |
| URL que devuelve otra lista M3U | Igual: ningún evento |

Separación entre dos cambios que provoca el fallo (6 intentos por caso):

| Estado del canal anterior | Falla | No falla |
|---|---|---|
| Ya reproduciendo | Hasta 1 ms (5 de 6 a 1 ms) | 2 ms o más |
| Todavía abriéndose | Todos los valores probados, hasta 16 ms | A 100 ms (un intento aparte) |

El registro local de la app (`~/.cache/tolochaiptv/tolochaiptv.log`) encaja: tras una ráfaga de
seis cambios en 1-2 segundos no vuelve a aparecer `first frame` en ningún canal, y reaparece en el
primero que se abre tras reiniciar. Hay otra ráfaga igual en la última sesión registrada.

## Suspected Code Paths

- `crates/tolocha-player/src/mpv/engine.rs:195` — `play` suma uno a `requested` por cada
  `loadfile`.
- `crates/tolocha-player/src/mpv/engine.rs:251` — `Tracker::current` exige que los `START_FILE`
  vistos sean **iguales** a los `loadfile` pedidos.
- `crates/tolocha-player/src/mpv/engine.rs:272` — si no coinciden, se descartan todos los eventos,
  incluido `PLAYBACK_RESTART`, del que sale `FirstFrame`.
- `crates/tolocha-core/src/playback.rs:310` — sin `FirstFrame` en 10 s, `tick` detiene el motor y
  falla con `Timeout`. Funciona como se diseñó; solo recibe información incompleta.
- `crates/tolocha-app/src/app/player.rs:195` — `start_channel` pide un `loadfile` por cada paso,
  sin agrupar ráfagas.

## Root Cause Hypothesis

Confianza: **alta**. El motor supone que cada `loadfile` produce exactamente un `START_FILE`, y no
es así. Si llega otro `loadfile` antes de que mpv empiece el anterior, mpv lo descarta sin emitir
`START_FILE` y faltan eventos. Si la URL es una lista, mpv emite uno por la lista y otro por su
entrada, y sobran. Los contadores nunca se vuelven a sincronizar, así que el desfase persiste
entre canales: mpv reproduce, pero la app no se entera.

No es un problema de buffer: en los casos que fallan mpv reproduce con normalidad. El código es
común a Linux, Windows y Android.

## Proposed Remediation

**Preferred**: identificar los ficheros en vez de contarlos. mpv asigna a cada `loadfile` un
`playlist_entry_id` creciente, lo devuelve al pedirlo y lo incluye en `START_FILE`. El motor
guardaría el id de la última petición y daría por actual todo fichero con id igual o mayor. Así:

- las cargas descartadas no importan;
- las entradas de una lista anidada son válidas, porque su id es mayor;
- si el evento llega antes de que `play` guarde el id, también se acepta.

Comprobado con libmpv: una ráfaga devolvió los ids 2, 3 y 4 y solo arrancó el 4; una lista con id 5
abrió su entrada con id 6; el siguiente `loadfile` fue el 7.

`libmpv2` 7.0.1 no expone el id en `Event::StartFile` ni el resultado de `command`. Hay que llamar a
`mpv_command_ret` y `mpv_wait_event` de `libmpv2-sys` (ya es dependencia transitiva) dentro de
`tolocha-player::mpv`, el módulo donde se permite `unsafe`.

**Alternativas**:
- Agrupar los cambios rápidos con una espera corta antes de `loadfile`. Reduce la frecuencia y
  ahorra conexiones, pero no arregla las listas anidadas ni la salida rápida, y retrasa el zapping.
- Poner los contadores a la par en cada `START_FILE`. Es un cambio mínimo y sin `unsafe`, pero
  puede atribuir al canal nuevo eventos del anterior.

**Files likely to change**:
- `crates/tolocha-player/src/mpv/engine.rs`
- `crates/tolocha-player/Cargo.toml` y `Cargo.toml` (dependencia directa de `libmpv2-sys`)
- `crates/tolocha-player/tests/mpv_engine.rs`
- `CHANGELOG.md`

**Tests to add or update** (en `mpv_engine.rs`, sin red externa):
- Varios `play` seguidos sin espera: llega `FirstFrame` del último, y también el del siguiente
  canal.
- `play` y `stop` inmediatos: el canal siguiente emite `FirstFrame`.
- URL que devuelve una lista M3U: llega `FirstFrame`, y también en el canal siguiente.
- Se mantiene `plays_fails_and_replaces`: el fichero sustituido no emite `StreamLost`.

## Risks & Considerations

- Más código `unsafe`: cada bloque necesita su comentario `// SAFETY:` y hay que liberar el
  resultado con `mpv_free_node_contents`.
- Al leer `END_FILE` directamente hay que conservar la traducción actual de errores.
- Posible fallo menor relacionado, visto en el código y no reproducido: los eventos ya emitidos
  viajan a la interfaz sin indicar su canal. Un error del canal anterior que llegue justo tras el
  cambio marcaría como fallido el nuevo. Llevar el id en los eventos lo cerraría, pero cambia el
  contrato `PlayerEngine`; conviene decidirlo aparte.
- Un canal realmente lento seguirá cortándose a los 10 segundos (FR-019). El registro muestra
  arranques correctos de hasta 7,2 s.

## Open Questions

- [NEEDS CLARIFICATION: ¿el mensaje que aparece es «El canal no arrancó»? Si es otro, puede haber
  una segunda causa.]
