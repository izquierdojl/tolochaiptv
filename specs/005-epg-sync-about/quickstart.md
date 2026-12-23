# Quickstart: validación por bloque

Se anota en `validation.md`. Repetir lo marcado con ▲ con teclado, solo ratón y solo mando. Referencias:
[modelo](./data-model.md), [teclas](./contracts/input-actions.md), [guía](./contracts/guide-xmltv.md),
[intercambio](./contracts/sync-protocol.md) y [copia](./contracts/backup-format.md).

## Pruebas automáticas (todos los bloques)

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Bloque C: «Acerca de»

```sh
scripts/release-server.py --version 9.9.9 --apk app-release.apk --port 8770
TOLOCHA_RELEASES_URL=http://IP:8770/latest cargo build --release
```

La compilación de ensayo admite las direcciones de ese servidor. Las de verdad se prueban sin la variable.

| Paso | Acción | Resultado esperado |
|---|---|---|
| 1 ▲ | Abrir «Acerca de» con `tcpdump` en marcha | Versión y sistema; ninguna conexión |
| 2 | Buscar con versión mayor, igual, menor, sin red y con respuesta 403 | Nueva, al día, al día, fallida y fallida, en menos de 10 s |
| 3 | Activar el aviso, arrancar dos veces el mismo día y reproducir | Una consulta y un aviso; el foco y el vídeo no cambian |
| 4 | «Ver la versión» en `.deb`, `.rpm`, AppImage, Flatpak y `.msi` | Se abre la página correcta |
| 5 ▲ | Móvil y caja: «Actualizar» sin el permiso y después con él | Explica, abre el ajuste, descarga, instala y conserva los datos |
| 6 | Cancelar; cortar la red; APK truncado; APK con otra firma; sin espacio | Motivo claro, sin instalador y sin restos en la caché |

## Bloque A: guía

```sh
scripts/make-guide.py --channels 5000 --days 7 --gzip --out guia.xml.gz
scripts/make-guide.py --edge --out raros.xml     # solapes, huecos, sin fin, cambio de hora, fechas malas
```

| Paso | Acción | Resultado esperado |
|---|---|---|
| 1 | Lista con guía declarada; esperar a un cambio de programa | «Ahora» en filas y panel; cambia solo en menos de 30 s |
| 2 | Comparar 100 canales con la guía | 95 % o más correctos y ninguno cruzado (SC-002) |
| 3 | Guía propia, desactivada, inaccesible y HTML | La usa; nada; conserva la anterior e indica el motivo |
| 4 ▲ | Programación de un canal, desde la lista y viéndolo | Hoy, mañana y ficha; el vídeo sigue |
| 5 ▲ | Parrilla de 500 canales: +3 h, «Ahora», otra carpeta, ver un canal | Abre en menos de 500 ms y va a 60 fps |
| 6 | Guía grande en la caja, con `--mem --fps`, viendo un canal | Menos de 60 s; menos de 250 MB; sin saltos |
| 7 | Sin conexión; lista de archivo con política «nunca» al día siguiente | Usa lo guardado; renueva la guía |
| 8 | `--bench-startup` y `--bench-zap` con 50.000 canales, antes y después | Sin empeorar más de un 10 % |
| 9 | Actualizar desde la 0.4.0 con listas guardadas y sin red; después, con red | Las listas siguen disponibles y hay copia de la base de datos; al detectar la guía la ofrece una vez y no descarga nada antes |

## Bloques B y D: datos compartidos y copia

**Antes de implementar**: prueba de descubrimiento entre un PC por cable, un móvil y la caja por wifi (R-67).

| Paso | Acción | Resultado esperado |
|---|---|---|
| 1 ▲ | Unir una caja recién instalada, solo con el mando | Viendo un canal en menos de 2 minutos |
| 2 | Código erróneo 5 veces; esperar 10 minutos | Se anula; no se recibe ningún dato |
| 3 | Unir dos equipos con datos, con una lista en común | Se conserva todo y la común no se repite |
| 4 | Favorito, orden, grupo oculto y lista en uno, con los dos abiertos | En el otro en menos de 30 s, sin mover el foco |
| 5 | Lo mismo sin contacto y con el reloj de uno atrasado 1 día | Se combinan al volver |
| 6 | Película hasta el minuto 5 en uno; abrirla en otro | Continúa ahí |
| 7 | Borrar una lista en uno mientras el otro la reproduce | Sigue hasta salir y después desaparece |
| 8 | Lista de archivo: unir, cambiar el archivo y actualizar | Llega la copia y se renueva |
| 9 | Retirar un dispositivo; dejar de compartir | Conservan sus datos y dejan de recibir |
| 9b | Dejar el grupo, borrar una lista y un favorito, y volver a unirse | Nada se borra en los demás y ambos vuelven |
| 9c | «Combinar» una copia que contiene una lista borrada en el grupo | Vuelve en todos, con sus favoritos |
| 9d ▲ | Elegir otro archivo en una lista recibida | Pasa a ser el origen y los demás reciben el nuevo contenido |
| 10 | Capturar el tráfico y buscar direcciones y nombres; revisar los registros | Nada legible |
| 11 ▲ | Exportar en Linux, Windows y Android e importar cada copia en los otros dos, vacíos (6 combinaciones), y en el propio | Todo recuperado (SC-013) |
| 12 | Importar con datos: «Combinar» y «Sustituir» | Según el modelo de datos |
| 13 | Contraseña errónea, archivo truncado y `kill -9` a mitad de la importación, 5 veces | Los datos no cambian. Las 20 de SC-015 son automáticas |
| 14 | Televisor sin selector de archivos | Lo indica y propone el código |
| 15 | Exportar 10 listas grandes en la caja durante la reproducción | Menos de 10 s y de 250 MB |

La batería de SC-008 (100 cambios, 3 dispositivos) es automática, con conexiones reales en `127.0.0.1`.
