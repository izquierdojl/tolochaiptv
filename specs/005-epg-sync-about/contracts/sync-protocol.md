# Contrato: intercambio entre dispositivos

Versión del protocolo: **1**. Puerto 47853, UDP para el anuncio y TCP para lo demás. Nada de esto funciona con «Compartir»
desactivado, salvo el rato en que se une un dispositivo.

## Anuncio (UDP multicast 239.255.84.76, TTL 1)

| Campo | Bytes | Contenido |
|---|---|---|
| Marca | 4 | `TLCH` |
| Versión | 1 | 1 |
| Tipo | 1 | 0: miembro; 1: esperando una unión |
| Número | 16 | Aleatorio en cada anuncio |
| Etiqueta | 16 | Tipo 0: BLAKE3 con la clave de anuncio del grupo sobre el número. Tipo 1: ceros |
| Puerto | 2 | TCP |
| Nombre | 0–64 | Solo en el tipo 1 |

Cada 10 s mientras falte algún miembro, y cada 2 s mientras se une. Un paquete no válido se ignora sin responder.

El primer byte de cada conexión TCP dice para qué es: `S`, una sesión; `J`, una unión.

## Unión

1. **A** (configurado) muestra un código de 8 dígitos durante 10 minutos. **B** elige A entre los que esperan y escribe el código.
2. B conecta. Intercambian los mensajes de SPAKE2, con papeles distintos.
3. Noise `XXpsk3_25519_ChaChaPoly_BLAKE2s` con esa clave. **Toda conexión iniciada cuenta como intento**, también si se corta.
4. A confirma. Hasta recibir la confirmación, B no envía ningún dato.
5. A envía el identificador del grupo, la clave de anuncio y los miembros, y registra a B. B recibe
   el estado completo, aplica `join_merge` (modelo de datos) y solo entonces empieza el intercambio normal.

El código se anula al usarse, a los 5 intentos, a los 10 minutos y al cerrar la pantalla. B no puede pertenecer a otro grupo.

## Sesión

Noise `XX`. Si la clave pública del otro no es de un miembro, se cierra con `NotAMember`; si es de uno retirado, con `Removed`.

Tramas Noise de hasta 65.535 bytes, cada una precedida de su longitud (2 bytes). El primer byte descifrado indica el contenido: `0`,
parte de un mensaje JSON con campo `type`; `1`, última parte de ese mensaje; `2`, trozo binario del archivo pedido. Máximo por mensaje
JSON: 1 MB.

| Mensaje | Contenido |
|---|---|
| `hello` | Protocolo, versión de la aplicación, nombre, plataforma, identificador del dispositivo y puerto en el que escucha |
| `confirm` | Solo al unir: identificador del grupo y clave de anuncio |
| `up_to_date` | No queda nada por enviar; una vez por sesión. Anterior a la 0.5.1 se ignora |
| `ping` | Latido |
| `items` | Hasta 500 elementos con marca y valor; `until` en el último de la ronda. Las listas van primero |
| `ack` | `seq` recibido |
| `get_file` / `file` | Hash; `file` anuncia el tamaño (64 MB como máximo) y le siguen los trozos binarios. Se comprueba el hash al terminar |
| `refresh_file` | Pide al origen que relea el archivo |
| `bye` | `NotAMember`, `Removed`, `Incompatible`, `Closing` |

- **Compatibilidad**: los campos desconocidos se ignoran. Una clase de elemento desconocida se conserva sin aplicar. Con otra versión
  del protocolo: `Incompatible`, y no se intercambia nada.
- **Validación**: un elemento mal formado cierra la sesión sin aplicar su bloque. Los límites de longitud son los del modelo.
- **Tiempos**: 5 s para conectar, 10 s para negociar, latido cada 15 s y cierre a los 45 s de silencio.
- **Registros**: identificadores abreviados y números; nunca direcciones de listas, nombres de canales ni claves.

En Android la sesión se cierra al pasar a segundo plano y se reabre al volver.
