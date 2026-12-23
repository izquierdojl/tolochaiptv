# Research: Películas y series: archivos de vídeo en línea

Continúa la numeración de 003. **Medido** significa comprobado el 2026-12-22 con mpv 0.40.0 y las opciones
del motor, sin salida de vídeo y decodificando por software, contra un servidor local a 40 Mbit/s con 30 ms
de espera por petición. Archivos sintéticos de 4 minutos: 1080p a 7,5 Mbit/s (mkv, mp4, ts) y 3 Mbit/s
(avi). Los paquetes llevan mpv 0.42.0: las pruebas automáticas deben pasar también con esa versión.

## R-43. Distinguir un vídeo de un canal en directo

- **Decision**: al abrir, una entrada es vídeo si tiene duración mayor que cero y además
  1. mpv la da por posicionable (`seekable=yes`), o
  2. no es posicionable, pero se conoce el tamaño del archivo (`file-size`) y el formato no es MPEG-TS ni
     HLS.
- **Medido**: la duración sola **no sirve**, porque mpv también la da en directo:

| Fuente | `duration` | `seekable` | `file-size` | Resultado |
|---|---|---|---|---|
| mkv, mp4, avi, ts en un servidor con rangos | fija | sí | sí | Vídeo |
| HLS terminado | fija | sí | — | Vídeo |
| mkv, avi en un servidor sin rangos | fija | no | sí | Vídeo sin saltos libres |
| ts en un servidor sin rangos | crece | no | sí | Directo |
| MPEG-TS y Matroska en directo | crece | no | no | Directo |
| HLS en directo | la de la ventana (12 s) | no | el de la lista | Directo |

- **Antes de abrir** (menú contextual y «Siguiente»): función pura sobre la dirección, sin conexión. Es vídeo
  si la ruta acaba en una extensión de archivo (`mkv`, `avi`, `mp4`, `m4v`, `mov`, `wmv`, `flv`, `webm`,
  `mpg`, `mpeg`, `vob`, `ogv`, `divx`, `3gp`) o empieza por `/movie/` o `/series/`. `ts` y `m3u8` no cuentan.
- **Riesgo**: un directo cuyo servidor diga admitir rangos se tomaría por vídeo. No se ha visto ninguno; si
  aparece, la señal es que su duración crece.
- **Alternatives considered**: decidir solo por la extensión (falla con direcciones sin ella y con directos
  mal nombrados).

## R-44. Saltos en todo el archivo

- **Decision**: `seek <destino> absolute+exact`. El destino se limita a entre 0 y la duración menos 1 s.
- **Medido** (hasta ver la imagen):

| Archivo | Dentro de lo cargado | Fuera de lo cargado |
|---|---|---|
| mkv, avi | 41–87 ms | 160–820 ms |
| mp4 | — | 640–910 ms |
| ts | — | 300–1.010 ms |
| avi sin índice | 81–390 ms | 7,8 s |
| mkv sin índice | — | más de 15 s hacia delante (recorre el archivo) |

- **Trampa 1**: saltar más allá del final termina el archivo. De ahí el límite de 1 s.
- **Trampa 2**: si no es posicionable, un salto fuera de la caché responde «success» y no hace nada, como en
  003 (R-29). En ese caso se aplica la comprobación de la caché que ya existe y se emite `JumpIgnored`.
- **Archivos sin índice**: el salto funciona, pero tarda. Se muestra la carga, y se puede saltar de nuevo o
  salir. No se pone un límite de tiempo: el archivo se está leyendo.

## R-45. Memoria: 32 MiB por delante y 16 MiB por detrás

- **Decision**: al reconocer un vídeo, fijar `demuxer-max-bytes=32MiB` y `demuxer-max-back-bytes=16MiB`; al
  abrir cualquier entrada, volver a los valores de directo (48 y 1). El total es el mismo de 003.
- **Rationale**: un servidor de archivos envía más deprisa que el tiempo real y llena los 48 MiB por
  delante, así que con los valores de directo no quedaría casi nada de lo ya visto (medido: 1 s por
  detrás). FR-012 pide conservar una parte.
- **Medido**: cambiar las opciones durante la reproducción surte efecto. A 7,5 Mbit/s quedan unos 35 s por
  delante; retroceder 10 s tarda 80 ms. Tras 20 saltos aleatorios (46 a 730 ms cada uno) mpv mantiene 46 MB
  en caché, repartidos en varios tramos, y la memoria propia del proceso no pasa de 195 MB.
- **Alternatives considered**: caché en disco (descartada en la aclaración); 48 MiB más 16 (rebasa el
  presupuesto del principio I).

## R-46. El final y el corte de red son el mismo evento

- **Medido**: si el servidor corta a mitad de archivo, mpv sigue con lo cargado y termina con
  `reason=eof`, exactamente igual que al llegar al final. No basta con mirar el motivo.
- **Decision**: decide la sesión del núcleo con la última posición publicada:
  1. faltan 5 s o menos → **final** (`Ended`);
  2. faltan más y el vídeo no es posicionable → **error** sin reconectar: reabrir empezaría en 0 (R-47). Se
     guarda la posición;
  3. faltan más y es posicionable → **corte**: reconexión de 001 (FR-020) desde esa posición.
- **Reintentos acotados**: la sesión recuerda el corte (`Cut`: posición más avanzada e intentos). Volver a
  reproducir **no** pone los intentos a cero, como sí pasa en directo; solo lo hacen avanzar 5 s más allá de
  esa posición absoluta o un salto del usuario. Agotados los tres, si se había llegado al 95 % es un final
  (duración mal estimada); si no, un error. Así cada serie de reintentos termina o avanza en el archivo, y no
  hay bucles.
- **Un segundo corte real** antes de avanzar 5 s cuenta como el intento siguiente, con su espera: no se
  confunde con el final, no marca «Visto» ni inicia la cuenta atrás.
- **Alternatives considered**: dar por final el segundo corte sin avance (perdía la posición si la red caía dos
  veces); reabrir desde 0 en servidores sin rangos (devuelve al principio por sorpresa y, en un archivo
  incompleto, se repite sin fin).
- **Medido**: con un corte de 10 s, reabrir con `start=<posición>` muestra la imagen en el mismo punto en
  0,95 s. Con la carga completa había más de 50 s por delante con los valores de 003 (unos 35 con los de
  R-45), así que un corte de 10 s ni se nota (SC-005).

## R-47. Continuar donde se dejó

- **Decision**: opción `start=<segundos>` de `loadfile`, por archivo, como las pistas (R-35).
- **Medido**: abrir en el minuto 2 tarda 266 ms, frente a 241 desde el principio, y no se ve el comienzo.
- **Casos medidos**:
  - servidor sin rangos: mpv ignora `start` y empieza en 0. La sesión lo detecta, avisa y conserva la
    posición guardada hasta superarla;
  - `start` más allá del final: el archivo termina en cuanto se abre. Si termina antes del primer fotograma,
    el motor lo vuelve a abrir desde el principio, una sola vez y sin emitir `Ended`;
  - duración distinta de la guardada en más de un 2 %: se salta a 0 al conocerla.
- **Alternatives considered**: abrir y saltar después (se ve el principio y son dos peticiones).

## R-48. Cambio de audio en un vídeo

- **Medido**: al fijar `aid` en un archivo posicionable, mpv vuelve a leer desde la posición actual y el
  audio nuevo se oye antes de 0,3 s, sin perder el punto.
- **Decision**: en los vídeos posicionables no se ejecuta `drop-buffers` (R-33), que solo hace falta en
  directo. En los no posicionables se mantiene, y se pierde lo que quedara cargado.

## R-49. Mantener pulsada la flecha

- **Decision**: la primera pulsación salta 10 s al momento. Si llega otra antes de 500 ms, el destino avanza
  sin saltar y se salta una vez, al soltar o a los 500 ms de la última. La velocidad depende del tiempo que
  se lleva pulsada, no del número de repeticiones: 60 s de vídeo por segundo hasta los 2 s, 240 hasta los 5
  y 600 después.
- **Rationale**: 2 horas se recorren en unos 16 s (FR-008 pide menos de 30) y el resultado es el mismo con
  un teclado que repite 30 veces por segundo que con un mando que repite 5. Pulsaciones sueltas seguidas
  suman 10 s cada una. Un salto por repetición lanzaría decenas de peticiones al servidor.
- **En la barra** se comparten el paso y la aceleración, pero **no** el salto inmediato: también la primera
  pulsación solo mueve la marca. Se salta una vez, con Enter u OK, al soltar una tecla mantenida o a los 500
  ms de la última pulsación; hasta entonces Volver lo cancela (FR-007).

## R-50. Guardar el progreso

- **Decision**: tabla nueva `video_progress` (migración 0003), con la clave de `track_choices`.
- **Sin bloquear la interfaz** (principio I): hoy `Db::call` espera la respuesta. Se añade un envío sin espera,
  que usan `save_progress`, `delete_progress` y el borrado de progreso de «Borrar historial». Los fallos se
  registran en el hilo de la base de datos, sin direcciones.
  - **Al cargar la lista**, `progress` se lee en un hilo de trabajo y el mapa llega con un mensaje. Abrir una
    entrada espera a ese mensaje sin bloquear: con el canal de arranque hace falta para saber dónde empezar.
  - **Al pasar a segundo plano** se guarda sin esperar. El aviso de Android llega por el hilo de Java y se
    encola para el de la interfaz, como las teclas. El proceso sigue vivo y la escritura tarda milisegundos;
    en el peor caso se pierden los 10 s que admite la especificación.
  - **Al cerrar** sí se espera, con `flush(2 s)`, pero **después** de terminar el bucle de eventos y con la
    ventana ya cerrada: no hay interfaz que bloquear, y el tope evita que el proceso se quede colgado.
- **Corte de luz**: con WAL y `synchronous=NORMAL` una confirmación reciente puede perderse. El guardado del
  progreso usa `synchronous=FULL` solo para esa operación: una escritura forzada cada 10 s, en el hilo de la
  base de datos.
- **Antigüedad sin reloj**: un contador creciente por lista en lugar de una fecha, para que un cambio de hora
  no altere qué se descarta. Se conservan 2.000 filas por lista.
- **En memoria**: un mapa por clave que se carga con la lista, como los favoritos. Las filas visibles lo
  consultan al dibujarse; las 50.000 entradas no guardan nada nuevo.

## R-51. Siguiente vídeo

- **Decision**: la cuenta atrás es estado del controlador del reproductor y la mueve un temporizador de 1 s
  de la aplicación, igual que los avisos. El siguiente es el de la lista de cambio de canal actual, **sin dar
  la vuelta** al llegar al último, y solo si es vídeo según R-43. El contador de tres encadenados está ahí
  también y se pone a cero con cualquier acción.
- **Segundo plano**: el mismo aviso que guarda el progreso cancela la cuenta atrás, para no abrir vídeos sin
  nadie delante. «Siguiente» queda disponible.
- **Límite conocido**: un episodio en una dirección sin extensión ni `/series/`, y nunca reproducido en esta
  sesión ni con progreso guardado, no se reconoce antes de abrirlo: no habrá cuenta atrás.

## R-52. Dependencias

- **Decision**: ninguna nueva. La barra es un componente propio de Slint con los tokens de `Theme`.
