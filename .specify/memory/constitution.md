# Constitución de TolochaIPTV

TolochaIPTV es un reproductor IPTV nativo, ligero y multiplataforma escrito en Rust. Esta
constitución fija los principios no negociables que rigen su especificación, diseño,
implementación y revisión.

## Core Principles

### I. Rendimiento como requisito funcional

El rendimiento es un requisito funcional, no una optimización posterior. Los siguientes
presupuestos DEBEN medirse en CI o en benchmarks reproducibles sobre el equipo de referencia
(mini-PC x86 de gama media y TV box Android con 2 GB de RAM):

| Métrica | Presupuesto |
|---|---|
| Arranque en frío hasta lista de canales visible (50.000 canales en caché local) | < 1 s |
| Carga y parseo de una lista M3U de 50.000 entradas | < 500 ms |
| Memoria propia en reposo (UI con lista cargada, sin reproducir) | < 180 MB |
| Memoria propia reproduciendo 1080p | < 250 MB |
| Cambio de canal (zapping) hasta primer fotograma, red estable | < 1,5 s |
| Fluidez de la interfaz | 60 fps sostenidos |

- La memoria propia es la anónima residente del proceso: no cuenta el driver gráfico ni las
  bibliotecas compartidas del sistema (docs/enmiendas/0002-presupuesto-de-memoria.md).
- Ninguna operación de E/S, red o parseo PUEDE ejecutarse en el hilo de UI ni bloquearlo.
- Cualquier regresión de rendimiento superior al 10 % respecto a la rama principal en una métrica
  medida BLOQUEA el merge.
- La decodificación por hardware DEBE usarse siempre que la plataforma y el códec la soporten; el
  respaldo a software es aceptable solo cuando no esté disponible.

**Justificación**: un reproductor IPTV se usa con listas enormes en hardware modesto; si no es
rápido y fluido, no cumple su función.

### II. Rust seguro y explícito

- Se usa Rust estable con la edición más reciente.
- `unsafe` SOLO se permite en módulos FFI aislados. Cada bloque `unsafe` DEBE ir precedido de un
  comentario `// SAFETY:` que documente la invariante que lo hace correcto.
- `unwrap()` y `expect()` están PROHIBIDOS en código de producción, salvo para invariantes
  demostrables, que DEBEN documentarse junto a la llamada. En tests están permitidos.
- Los errores DEBEN ser tipados: `thiserror` en las librerías; `anyhow` solo en el binario.
- `cargo fmt --check`, `cargo clippy -- -D warnings` y `cargo deny` (licencias y
  vulnerabilidades) son obligatorios en CI y su fallo bloquea el merge.

**Justificación**: la seguridad de memoria y el manejo explícito de errores son la razón de elegir
Rust; se protegen con herramientas, no con buena voluntad.

### III. Arquitectura en capas desacopladas

- El núcleo (listas, parser, grupos, favoritos, búsqueda, persistencia) es una librería pura que
  NO DEBE depender de la UI ni del motor de vídeo, y DEBE poder testearse en aislamiento.
- El motor de reproducción y la UI se acceden a través de interfaces (traits), de forma que
  puedan sustituirse o simularse (mocks/fakes) en tests.
- El código específico de plataforma vive en módulos dedicados; todo lo demás es común. Ningún
  módulo común PUEDE contener lógica condicionada por plataforma salvo a través de esas
  abstracciones.

**Justificación**: el desacoplamiento permite cambiar de motor de vídeo o de toolkit sin tocar la
lógica, y hace viable el TDD del núcleo.

### IV. Calidad verificada (test-first en el núcleo)

- TDD es OBLIGATORIO en el núcleo (parser, modelo de datos, búsqueda y persistencia): el test se
  escribe primero, se comprueba que falla y después se implementa (rojo → verde → refactor).
- DEBE mantenerse una batería de fixtures con listas M3U/M3U8 reales y "sucias": atributos mal
  formados, codificaciones mixtas, líneas vacías, `#EXTVLCOPT`, duplicados y listas enormes.
- El parser DEBE cubrirse con tests de propiedades (property-based) y fuzzing; nunca PUEDE
  provocar un pánico con ninguna entrada.
- La cobertura mínima del núcleo es del 85 %; bajar de ese umbral bloquea el merge.

**Justificación**: las listas IPTV del mundo real son caóticas; solo una verificación sistemática
garantiza que el núcleo no falle con ellas.

### V. Paridad total de entrada

- Toda acción de la aplicación DEBE poder realizarse con ratón, solo con teclado y con mando a
  distancia/D-pad (Android TV). Una funcionalidad que no ofrezca las tres vías NO está terminada.
- El foco DEBE ser siempre visible e inequívoco.
- La interfaz DEBE ser apta para uso a "10 pies" (a distancia, en TV): tamaños, contraste y
  navegación pensados para ello.

**Justificación**: el uso principal en TV no admite interfaces que dependan del puntero.

### VI. Multiplataforma con prioridades claras

- Plataformas primarias: Linux (X11 y Wayland) y Android (móvil y Android TV, API 26+). Un fallo
  en una plataforma primaria bloquea la entrega.
- Plataforma secundaria: Windows. DEBE compilar y funcionar, pero sus problemas NO bloquean
  entregas.
- El comportamiento funcional DEBE ser idéntico en todas las plataformas; solo pueden diferir la
  integración con el sistema y la presentación necesaria para cada factor de forma.

**Justificación**: prioridades explícitas evitan que una plataforma secundaria frene el producto
sin renunciar a ella.

### VII. Privacidad y neutralidad

- Cero telemetría, analítica o conexiones de red no iniciadas por el usuario.
- Las credenciales y las URLs con tokens DEBEN almacenarse en el almacén seguro del sistema cuando
  exista, y NUNCA PUEDEN escribirse en logs, mensajes de error ni volcados (se redactan).
- La aplicación es exclusivamente un reproductor: NO incluye, sugiere ni distribuye contenido ni
  listas.

**Justificación**: el usuario confía al reproductor sus suscripciones y credenciales; esa
confianza no se negocia, y la neutralidad delimita la responsabilidad del proyecto.

### VIII. Simplicidad y dependencias mínimas

- Cada dependencia nueva DEBE justificarse por escrito en el plan o el PR (tamaño, estado de
  mantenimiento, licencia compatible y alternativa con la biblioteca estándar descartada).
- Se prefiere la biblioteca estándar.
- YAGNI: NO se implementa nada fuera del alcance especificado.

**Justificación**: cada dependencia es superficie de ataque, tamaño de binario y coste de
mantenimiento; y cada funcionalidad no pedida, deuda.

### IX. Robustez ante redes y fuentes imperfectas

- Los fallos de red o de streams DEBEN gestionarse con mensajes claros para el usuario y
  reintentos acotados (número y espera máximos definidos); NUNCA PUEDEN colgar ni cerrar la
  aplicación.
- La aplicación DEBE funcionar sin conexión con los datos en caché (listas, grupos, favoritos,
  búsqueda).

**Justificación**: las fuentes IPTV fallan con frecuencia; el reproductor debe degradarse con
elegancia en lugar de romperse.

### X. Identidad visual Tolocha

- La interfaz DEBE evocar el pinar de la sierra de Tolocha (Bajo Aragón) y ser reconocible como
  parte de la familia Tolocha junto con TolochaRadio: superficies en verdes de pino oscuros,
  ocre como color de marca y de foco, y musgo como tono de éxito.
- `docs/identidad-visual.md` es la fuente única de los tokens de diseño (colores, tipografía,
  espaciado, foco, movimiento). El código DEBE consumirlos desde un único módulo de tema;
  ningún componente PUEDE usar colores, tamaños ni tiempos literales fuera de él.
- Todo texto DEBE tener un contraste mínimo de 4,5:1 sobre su fondo, y el indicador de foco no
  PUEDE depender solo del color.
- Ningún recurso decorativo (texturas, desenfoques, transparencias en cascada, animaciones
  ornamentales, fuentes incrustadas) PUEDE comprometer los presupuestos del principio I.

**Justificación**: una identidad propia y coherente entre los productos Tolocha da carácter al
reproductor sin sacrificar legibilidad a distancia ni rendimiento.

## Idioma y convenciones

- Los documentos del proyecto (constitución, especificaciones, planes, tareas, documentación de
  usuario) se escriben en español.
- El código, los identificadores, los comentarios de código y los mensajes de commit se escriben
  en inglés.
- Commits según Conventional Commits; versionado de la aplicación según SemVer; `CHANGELOG.md`
  mantenido en cada versión publicada.

## Flujo de trabajo y puertas de calidad

- Toda funcionalidad sigue el ciclo specify → clarify → plan → tasks → implement. Cada PR DEBE
  referenciar su especificación.
- El "Constitution Check" del plan DEBE evaluar los diez principios; cualquier excepción se
  registra en la tabla de seguimiento de complejidad con su justificación.
- Puertas que bloquean el merge en CI:
  - `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo deny`.
  - Tests del núcleo verdes y cobertura del núcleo ≥ 85 %.
  - Benchmarks de rendimiento sin regresiones > 10 % y dentro de los presupuestos del principio I.
  - Fuzzing/property tests del parser sin pánicos.
- La revisión de cada PR DEBE comprobar explícitamente la paridad de entrada (V), la ausencia de
  conexiones no iniciadas por el usuario y de secretos en logs (VII), y la justificación de
  dependencias nuevas (VIII), y el uso exclusivo de tokens de diseño con contraste suficiente (X).

## Governance

- Esta constitución prevalece sobre cualquier otra guía, convención o práctica del proyecto. En
  caso de conflicto, se aplica la constitución.
- Las enmiendas requieren:
  1. Un documento de motivación que describa el cambio y su razón.
  2. El incremento de la versión de la constitución.
  3. Una revisión de impacto sobre las especificaciones, planes y tareas existentes, con las
     actualizaciones necesarias.
- Política de versionado de la constitución (SemVer):
  - MAJOR: eliminación o redefinición incompatible de principios o reglas de gobierno.
  - MINOR: principio o sección nuevos, o ampliación material de una regla.
  - PATCH: aclaraciones, redacción o correcciones sin cambio semántico.
- Cumplimiento: cada plan y cada PR verifican el cumplimiento de esta constitución; las
  desviaciones solo se aceptan justificadas y registradas, y nunca para los presupuestos de
  rendimiento, las puertas de CI ni el principio VII.

**Version**: 1.2.0 | **Ratified**: 2026-12-20 | **Last Amended**: 2026-12-21
