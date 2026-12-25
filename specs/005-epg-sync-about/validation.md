# Validación de la especificación 005

## Línea base (T001)

`dev` en afd9f9c, compilación de producción, PC de desarrollo (Ryzen 5 5500U), lista de 50.040 canales (40 en directo
local y 50.000 generados). Script: tres arranques y 20 cambios de canal.

| Medida | Resultado |
|---|---|
| Arranque con la lista en caché | 370, 390, 380 ms |
| Memoria privada tras arrancar | 129, 131, 129 MB |
| Cambio de canal (mediana / máximo) | 125 / 133 ms |

Caja Android TV (T002, usuario): pendiente.

## Bloque A: medidas con la guía cargada (T058)

Misma lista de 50.040 canales, con una guía de 500 canales y 63.911 programas (`guide.xml.gz`, 1,3 MB; base
de la guía, 9,7 MB). Compilación de producción, mismo PC.

| Medida | Resultado | Frente a T001 |
|---|---|---|
| Arranque con la lista y la guía guardadas | 380, 360, 350 ms | sin empeorar |
| Memoria privada tras arrancar | 131, 131, 133 MB | +2 MB |
| Memoria privada en reposo (`--mem`) | 133 MB | — |
| Primer arranque, mientras se descarga y guarda la guía | 175 MB | — |
| Cambio de canal | **no medido** | ver nota |

Nota: el cambio de canal no se ha podido medir. El escritorio no estaba dibujando la ventana y los 20
cambios acaban sin primera imagen, también con el binario 0.4.0 de referencia y sin guía. Repetir con la
pantalla encendida.

## Versión 0.5.0 completa (T058, T100)

2026-12-23, mismo PC, compilación de producción, misma lista de 50.040 canales. La guía (500 canales) está cargada.

| Medida | Sin guía | Con guía | Frente a T001 |
|---|---|---|---|
| Arranque con la lista guardada | 370, 370, 390 ms | 380, 390, 370 ms | sin empeorar |
| Memoria privada tras arrancar | 126, 127, 126 MB | 131, 132, 129 MB | +2 MB como mucho |
| Memoria privada en reposo (`--mem`) | — | 132 MB | — |
| Primer arranque, con la descarga de la guía | 108 MB | 170 MB | por debajo de 180 MB |
| Cambio de canal (mediana / máximo), 20 cambios | 127 / 147 ms | 128 / 138 ms | +2 % de mediana; el máximo sin guía, +11 % |

El máximo sin guía es un solo cambio (147 ms frente a 133); la mediana no cambia y el objetivo de 2 s se cumple
con holgura. Con esto queda medido el cambio de canal que faltaba en el bloque A. Las medidas se han tomado con
compartir desactivado.

Cobertura de líneas de `tolocha-core` y `tolocha-store` (T100): **90,3 %** (mínimo 85 %), medida con
`-C instrument-coverage` y `llvm-cov`. El fichero menos cubierto es `tolocha-store/src/changes.rs` (73 % por sus
propias pruebas; el resto se ejercita desde `tolocha-sync` y `tolocha-app`, que no cuentan).

## Bloque B en Android (emulador, 2026-12-23)

APK x86_64 de depuración en un emulador (API 37), manejado con teclas de mando, y un proceso del PC con
`tolocha-sync` unido por un túnel de `adb`:

- El emulador muestra el código, el PC se une y llega una lista con credenciales, que carga sus 50.040 canales.
- Mientras comparte mantiene el bloqueo de multidifusión y el puerto 47853; en segundo plano suelta los dos, y
  los recupera al volver.
- El registro del sistema no contiene las credenciales.

Sin comprobar: el descubrimiento por multidifusión entre aparatos reales, porque el emulador está detrás de NAT.

## Pasos manuales

Copia de quickstart.md. Marcar «ok», «falla» o «pendiente»; ▲ se repite con teclado, solo ratón y solo mando.

#### Bloque C: «Acerca de»
| Paso | Acción | Resultado esperado | Resultado |
|---|---|---|---|
| 1 ▲ | Abrir «Acerca de» con `tcpdump` en marcha | Versión y sistema; ninguna conexión | pendiente |
| 2 | Buscar con versión mayor, igual, menor, sin red y con respuesta 403 | Nueva, al día, al día, fallida y fallida, en menos de 10 s | pendiente |
| 3 | Activar el aviso, arrancar dos veces el mismo día y reproducir | Una consulta y un aviso; el foco y el vídeo no cambian | pendiente |
| 4 | «Ver la versión» en `.deb`, `.rpm`, AppImage, Flatpak y `.msi` | Se abre la página correcta | pendiente |
| 5 ▲ | Móvil y caja: «Actualizar» sin el permiso y después con él | Explica, abre el ajuste, descarga, instala y conserva los datos | pendiente |
| 6 | Cancelar; cortar la red; APK truncado; APK con otra firma; sin espacio | Motivo claro, sin instalador y sin restos en la caché | pendiente |
#### Bloque A: guía
| Paso | Acción | Resultado esperado | Resultado |
|---|---|---|---|
| 1 | Lista con guía declarada; esperar a un cambio de programa | «Ahora» en filas y panel; cambia solo en menos de 30 s | pendiente |
| 2 | Comparar 100 canales con la guía | 95 % o más correctos y ninguno cruzado (SC-002) | pendiente |
| 3 | Guía propia, desactivada, inaccesible y HTML | La usa; nada; conserva la anterior e indica el motivo | pendiente |
| 4 ▲ | Programación de un canal, desde la lista y viéndolo | Hoy, mañana y ficha; el vídeo sigue | pendiente |
| 5 ▲ | Parrilla de 500 canales: +3 h, «Ahora», otra carpeta, ver un canal | Abre en menos de 500 ms y va a 60 fps | pendiente |
| 6 | Guía grande en la caja, con `--mem --fps`, viendo un canal | Menos de 60 s; menos de 250 MB; sin saltos | pendiente |
| 7 | Sin conexión; lista de archivo con política «nunca» al día siguiente | Usa lo guardado; renueva la guía | pendiente |
| 8 | `--bench-startup` y `--bench-zap` con 50.000 canales, antes y después | Sin empeorar más de un 10 % | pendiente |
| 9 | Actualizar desde la 0.4.0 con listas guardadas y sin red; después, con red | Las listas siguen disponibles y hay copia de la base de datos; al detectar la guía la ofrece una vez y no descarga nada antes | pendiente |
#### Bloques B y D: datos compartidos y copia
| Paso | Acción | Resultado esperado | Resultado |
|---|---|---|---|
| 1 ▲ | Unir una caja recién instalada, solo con el mando | Viendo un canal en menos de 2 minutos | pendiente |
| 2 | Código erróneo 5 veces; esperar 10 minutos | Se anula; no se recibe ningún dato | pendiente |
| 3 | Unir dos equipos con datos, con una lista en común | Se conserva todo y la común no se repite | pendiente |
| 4 | Favorito, orden, grupo oculto y lista en uno, con los dos abiertos | En el otro en menos de 30 s, sin mover el foco | pendiente |
| 5 | Lo mismo sin contacto y con el reloj de uno atrasado 1 día | Se combinan al volver | pendiente |
| 6 | Película hasta el minuto 5 en uno; abrirla en otro | Continúa ahí | pendiente |
| 7 | Borrar una lista en uno mientras el otro la reproduce | Sigue hasta salir y después desaparece | pendiente |
| 8 | Lista de archivo: unir, cambiar el archivo y actualizar | Llega la copia y se renueva | pendiente |
| 9 | Retirar un dispositivo; dejar de compartir | Conservan sus datos y dejan de recibir | pendiente |
| 9b | Dejar el grupo, borrar una lista y un favorito, y volver a unirse | Nada se borra en los demás y ambos vuelven | pendiente |
| 9c | «Combinar» una copia que contiene una lista borrada en el grupo | Vuelve en todos, con sus favoritos | pendiente |
| 9d ▲ | Elegir otro archivo en una lista recibida | Pasa a ser el origen y los demás reciben el nuevo contenido | pendiente |
| 10 | Capturar el tráfico y buscar direcciones y nombres; revisar los registros | Nada legible | pendiente |
| 11 ▲ | Exportar en Linux, Windows y Android e importar cada copia en los otros dos, vacíos (6 combinaciones), y en el propio | Todo recuperado (SC-013) | pendiente |
| 12 | Importar con datos: «Combinar» y «Sustituir» | Según el modelo de datos | pendiente |
| 13 | Contraseña errónea, archivo truncado y `kill -9` a mitad de la importación, 5 veces | Los datos no cambian. Las 20 de SC-015 son automáticas | pendiente |
| 14 | Televisor sin selector de archivos | Lo indica y propone el código | pendiente |
| 15 | Exportar 10 listas grandes en la caja durante la reproducción | Menos de 10 s y de 250 MB | pendiente |

## Correcciones tras probar la 0.5.0 (2026-12-24)

| Comprobación | Resultado |
|---|---|
| Dos equipos Debian reales se encuentran y se unen por la red, con el puerto 47853 UDP y TCP abierto en ambos | correcto (usuario) |
| Pruebas automáticas del espacio de trabajo, `clippy` y `fmt` | 692 correctas, sin avisos |
| Motor real (`tolocha-player --features mpv`) | 26 correctas |
| SC-016: servidor que tarda 25 s en servir una posición avanzada | 20 de 20 aperturas y 20 de 20 saltos en el punto pedido |
| SC-017: cierre inmediato tras un cambio, con otro dispositivo en contacto | 20 de 20 (`the_last_change_is_there_when_it_closes`) |
| Película MP4 de 2 horas en el minuto 80, a 3 Mbit/s, en la aplicación | primera imagen a los 11,4 s; con el límite de 10 s no llegaba |
| La misma en MKV | 1,1 s |
| La misma en AVI (2,9 GB), a 3 Mbit/s | más de 58 s: agota casi todo el plazo; a 12 Mbit/s, 29 s |
| «Desde el principio» en el aviso y en la carga, y «⋮» en las filas | vistos en capturas |
| Películas que fallaban | correcto (usuario) |
| Ficha en la parrilla y durante la reproducción, «Ver canal» e «Inf. técnica» | vistas en capturas, con una guía de prueba |
| Cerrar durante la reproducción, 24 veces | 0 errores; antes, 6 de 24 |
