# Contrato: archivo de copia de seguridad (`.tolocha`)

Nombre propuesto: `TolochaIPTV-AAAA-MM-DD.tolocha`.

| Campo | Bytes | Contenido |
|---|---|---|
| Marca | 8 | `TOLOCHAB` |
| Formato | 2 | 1 (little-endian, como el resto) |
| Memoria, pasadas, hilos | 4 + 4 + 4 | Argon2id: 19.456 KiB, 4 y 1 |
| Sal | 16 | Aleatoria |
| Prefijo | 7 | Aleatorio |
| Contenido | resto | Trozos de 1 MiB cifrados con ChaCha20-Poly1305, cada uno con sus 16 bytes de autenticación |

El número de cada trozo son el prefijo, un contador de 4 bytes (big-endian) y un byte que vale 1 solo en el último, de modo que cortar,
repetir o cambiar el orden se detecta. La cabecera entera va autenticada en todos los trozos.

**Contenido**, tras descifrar y descomprimir (gzip): longitud del JSON (4 bytes), JSON y, seguidos, los archivos de las listas. Cada
lista de archivo indica desplazamiento y longitud.

## Reglas

- Contraseña: mínimo 8 caracteres, normalizada a NFC para que valga entre plataformas.
- Al leer se limitan la memoria de Argon2 a 256 MiB, las pasadas a 16, el JSON a 64 MB, cada lista de archivo a 64 MB y el total a
  1 GB, contra archivos preparados.
- Al exportar rigen los mismos límites: una lista de archivo mayor de 64 MB va sin contenido, y se indica; por encima de 1 GB no se exporta.
- Marca distinta → `NotABackup`, antes de pedir la contraseña. Formato mayor → `NewerFormat`.
- Fallo al descifrar → `WrongPasswordOrDamaged`: no se puede distinguir, y el mensaje menciona ambas causas.
- Campos nuevos: opcionales y con valor por defecto. Quitar o cambiar el significado de uno exige subir el formato y seguir leyendo los
  anteriores (FR-051). Se guarda un archivo de ejemplo de cada formato en las pruebas.
- El archivo no revela nada sin la contraseña, salvo que es una copia de TolochaIPTV y su tamaño.
