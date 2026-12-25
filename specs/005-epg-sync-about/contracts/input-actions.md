# Contrato: acciones de entrada (cambios)

Amplía el [contrato de 004](../../004-video-files/contracts/input-actions.md). `input::map_key` sigue siendo la única tabla de
teclas. En todas las pantallas: ratón y toque pulsan, las flechas mueven el foco, Enter u OK activan, Esc o Atrás vuelven.

## Ajustes

Orden: idioma, canal al arrancar, avisar de versiones nuevas, guía de la lista, compartir, copia de seguridad, «Acerca de» y
grupos. Las filas pasan a tener nombre en lugar de número (`SettingsBridge.focused`).

## Acerca de

Botones: «Buscar actualizaciones»; con versión nueva, «Actualizar» (Android) o «Ver la versión» (escritorio); «Página del proyecto» y
«Licencias». Durante la descarga, «Cancelar». Las novedades se desplazan con `↑` y `↓`.

## Guía

| Tecla | Navegación | Reproducción |
|---|---|---|
| `G`, Guía del mando (`KEYCODE_GUIDE`) | Parrilla de la carpeta actual | Parrilla sobre el vídeo, que sigue |
| Botón «Guía» | Barra superior | Segunda fila del panel, tras «Canales» |
| «Programación» del menú contextual | Programación del canal | Igual, desde la lista lateral; botón en la información |

| Tecla | Parrilla | Programación de un canal |
|---|---|---|
| `←` / `→` | Programa anterior o siguiente; desplaza las horas | Día anterior o siguiente |
| `↑` / `↓` | Canal anterior o siguiente, en la misma hora | Programa anterior o siguiente |
| RePág / AvPág, CH± | Página de canales | Página de programas |
| `Inicio` | Volver a «Ahora» | Volver a «Ahora» |
| Enter / OK, clic | Ficha; en emisión, con «Ver canal» enfocado | Ficha |
| `I`, Menú, clic derecho, pulsación larga | Ficha | Ficha |
| Rueda; arrastrar | Canales; canales y horas | Programas |

- Ficha: `←` y `→` cambian de botón, `↑` y `↓` desplazan el texto; Esc, Atrás o la tecla que la abrió la cierran.
- Reproducción: `I` o «Información» abre la ficha del programa en emisión, con «Inf. técnica» y «Cerrar». Sin programa que
  mostrar, o con los datos técnicos a la vista, los muestra u oculta como en 003.
- Al pasar de canal se enfoca el programa que contiene la hora de referencia; esa hora solo cambia con `←` y `→`.
- Encima de la parrilla: carpeta (se cambia desde ahí), día, «Ahora», y título y horario completos del programa enfocado.
- Lista anterior a la 0.5.0 con guía detectada: aviso con «Activar guía» y «Ahora no», una sola vez.
- Un hueco se enfoca como «Sin información». Un canal sin guía ocupa una sola celda.

## Compartir

- Sin compartir: «Mostrar código» y «Escribir código». El código se escribe con teclas numéricas o con el teclado «123» existente.
- En un grupo: dispositivos con nombre y último contacto, «Añadir dispositivo», «Sincronizar ahora», «Cambiar nombre», «Retirar» y «Dejar
  de compartir». Las dos últimas piden confirmación, con el foco en «Cancelar».

- Lista de archivo recibida: en «Listas», su origen se muestra como «Copia de <dispositivo>» y «Editar» ofrece «Elegir otro archivo». Al
  guardarlo, este dispositivo pasa a ser el de origen; antes lo explica.

## Copia de seguridad

- «Exportar»: contraseña dos veces, con opción de verla, y destino. «Importar»: archivo, contraseña, resumen y «Combinar» o «Sustituir».
- «Sustituir» pide confirmación, con el foco en «Cancelar».
