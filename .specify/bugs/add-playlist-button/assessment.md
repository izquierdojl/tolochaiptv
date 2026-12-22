# Bug Assessment: El botón «Añadir lista» no abre el formulario si ya hay listas

- **Slug**: add-playlist-button
- **Created**: 2026-12-22
- **Source**: pasted text
- **Verdict**: valid
- **Severity**: high

## Report (verbatim or summarized)

> En la aplicación Linux ( supongo que pasara en todas ), en la gestión de Listas, al pulsar
> sobre nueva lista cuando ya hay una creada, no permite incluir una adicional. Vuelve a la
> lista principal de canales. Supongo que hay un problema con ese botón, revisalo.

## Symptom

En la gestión de listas, al pulsar con el puntero «+ Añadir lista» habiendo ya una lista, se
vuelve a la vista de canales. Debería abrirse el formulario para añadir otra.

## Reproduction

1. Tener al menos una lista creada.
2. Abrir la gestión de listas (barra superior o tecla `L`). El foco queda en la lista activa.
3. Pulsar «+ Añadir lista» con el ratón o el dedo.
4. Se reactiva la lista enfocada y se muestran los canales; el formulario no se abre.

No se ha reproducido en la aplicación en marcha. La secuencia se deduce del código, y la prueba
`switcher_opens_on_the_active_playlist_and_activates` (pasa) fija el comportamiento que la
provoca: recién abierta la vista, `Action::Activate` devuelve `Activate(lista activa)`.

Con el teclado o el mando funciona: hay que subir el foco hasta el botón, y entonces
`Activate` sí devuelve `Add`. Es una forma de evitar el fallo mientras tanto.

## Suspected Code Paths

- `crates/tolocha-app/src/app/mod.rs:447` — `lists.on_add` llama a `v.apply(Action::Activate)`,
  que actúa sobre el elemento enfocado y no sobre el botón pulsado. **Origen del fallo.**
- `crates/tolocha-ui/src/controllers/playlists.rs` (`PlaylistsView::new`) — con listas, el foco
  inicial es la activa; solo es `Add` si no hay ninguna.
- `crates/tolocha-ui/src/controllers/playlists.rs` (`activate`) — con una fila enfocada devuelve
  `Activate(id)` o la acción del botón enfocado de esa fila.
- `crates/tolocha-app/src/app/manage.rs` (`switch_to`) — carga la lista y muestra los canales:
  el síntoma visible.
- `crates/tolocha-ui/ui/views/playlists.slint:151` — el botón está bien conectado a
  `PlaylistsBridge.add()`; no hay que cambiarlo.

## Root Cause Hypothesis

El clic no mueve antes el foco al botón. Los otros clics de la vista usan `select_row` y
`select_action`, que fijan el foco y luego actúan; «Añadir lista» no tiene un equivalente y
reutiliza la activación genérica. Existe desde que se creó la vista (`edd37a0`). Confianza: alta.

El código es común a todas las plataformas, así que afecta a cualquiera que use puntero o
pantalla táctil, no solo a Linux.

El efecto depende del foco: si estaba en un botón de la fila, el clic ejecuta ese botón (Editar,
Actualizar, cambiar la política o Eliminar, este último con confirmación).

La severidad es alta porque impide añadir una segunda lista con puntero o táctil, una función
básica. No hay pérdida de datos directa.

## Proposed Remediation

**Preferred**: añadir a `PlaylistsView` un método `select_add()`, análogo a `select_row` y
`select_action`, que ponga el foco en `PlaylistsFocus::Add` y devuelva `PlaylistsEffect::Add`.
Usarlo en `lists.on_add` en lugar de `v.apply(Action::Activate)`. El resto del flujo ya existe:
`playlists_do` abre el formulario y marca `back_to_playlists`.

**Alternatives** (optional):
- Que `on_add` llame directamente a `Ui::open_form`: más corto, pero se pierde
  `back_to_playlists` y, al cancelar, no se volvería a la gestión de listas.

**Files likely to change**:
- `crates/tolocha-ui/src/controllers/playlists.rs`
- `crates/tolocha-app/src/app/mod.rs`
- `crates/tolocha-ui/tests/manage.rs`

**Tests to add or update**:
- En `manage.rs`: con listas y el foco en la activa, `select_add()` devuelve `Add` y deja el
  foco en `Add`.
- El mismo caso con el foco en un botón de fila (por ejemplo, Eliminar).
- Estas pruebas cubren el controlador, no la conexión de `mod.rs`. Verificar además a mano que
  el clic abre el formulario y que cancelar vuelve a la gestión de listas.

## Risks & Considerations

- Riesgo bajo: cambio pequeño, sin migraciones ni cambios de API externa.
- El teclado y el mando siguen usando `apply(Action::Activate)` y no deben cambiar.
- `Action` se usa en más sitios de `mod.rs`, así que el `import` se mantiene.

## Open Questions

- Ninguna que bloquee la corrección.
