# Registros

Un registro guarda toda la configuración del panel en una posición para
que una sola pulsación la recupere: el estilo y su tempo, la variación
Principal, las partes silenciadas y los faders de las partes, el inicio y la parada sincronizados,
el acompañamiento activado o no, la transposición, el sonido de cada
parte del teclado (o el plugin, con sus ajustes, o el órgano de
drawbars, con sus drawbars), su volumen, octava, activación, efecto de
inserción (FX) y arpegiador, el punto de división, los acordes de la mano
izquierda, el modo de acordes, la reverberación, el chorus y la
ecualización y, si lo marcas, el [bucle de acordes](#the-chord-loop); y,
cuando se guarda con una canción MIDI delante, la
canción con su proporción de tempo, silencios, solos y faders de los
canales (consulta
[Canciones MIDI](songs.md#songs-in-registrations-and-setlists)).

## Los registros {#the-registrations}

**REGISTROS**, en el ala de interpretación a la derecha de la pantalla,
muestra el nombre del **banco** seleccionado, una tecla por posición en
dos filas (su número sobre su nombre; una posición vacía aparece en
gris, y la última recuperada está iluminada), las flechas del banco, una
tecla **+** que añade un banco, **GUARDAR** y **CONGELAR**. La línea
superior de la pantalla muestra el último registro recuperado, y su
línea inferior el banco.

- **Recuperar**: pulsa una posición. Todo lo que guarda se aplica a la
  vez. Mientras el estilo suena, un estilo distinto entra en la siguiente
  barra de compás y el estilo sigue sonando; recuperar nunca lo inicia
  ni lo detiene. Si el archivo de estilo de una posición ya no está, se
  queda el estilo actual y se aplica el resto.
- **Guardar**: pulsa **GUARDAR** (se ilumina: modo guardar) y luego una
  posición (o la tecla de su número). Una ventana pide un nombre,
  rellenado con el nombre del estilo; **Guardar** conserva la
  configuración actual en esa posición, reemplazando lo que tenía.
  **Cancelar** sale del modo guardar.
- **Bancos**: las flechas van al banco anterior o siguiente (del último
  vuelven al primero); **+** añade un banco vacío llamado *Bank N*.

El número de registros por banco se fija en **Ajustes › Acompañamiento**
(1–16, 8 por defecto).

## El bucle de acordes {#the-chord-loop}

Cuando hay un [bucle de acordes](getting-started.md#the-chord-loop), la
ventana de guardar tiene una casilla **Bucle de acordes** con su longitud.
Está marcada cuando el bucle está activado, cuando lo has grabado después
de recuperar el último registro, o cuando la posición ya guarda ese mismo
bucle, para que los acordes de un tema no acaben en otro. Una posición
guardada desde un control MIDI sigue la misma regla.

Recuperar un registro con bucle lo deja listo: desactivado si el bucle
estaba desactivado; si sonaba uno, el nuevo entra en el siguiente compás.
Un registro sin bucle no toca el tuyo. Recuperar un bucle mientras grabas
otro termina la grabación sin conservarla.

## Congelar {#freeze}

**CONGELAR** (iluminado mientras haya algo congelado) lista las partes de un registro que la recuperación puede
dejar como están: *Estilo, tempo, variación y bucle de acordes* (con las partes
silenciadas y la canción MIDI), *Sonidos del teclado* (con sus efectos de
inserción y plugins), *División y modo de acordes*, *Transposición* y
*Efectos*. Un grupo marcado se queda como está al recuperar una posición;
guardar sigue conservándolo todo. El inicio y la parada sincronizados y
el acompañamiento activado o no siempre se recuperan.

## Teclas y controles {#keys-and-controls}

| Tecla | Acción |
|---|---|
| 1–8 | Recuperar la posición 1–8 (en modo guardar, guardar en ella, pidiendo un nombre) |
| Re Pág / Av Pág | Banco anterior / siguiente |
| S | Modo guardar |

Cada posición hasta la 16, las flechas de banco y el modo guardar también
se pueden asignar a un control MIDI o a un pedal en **Ajustes ›
Controles**. Una posición pulsada desde un control MIDI en modo guardar
guarda en el acto, con el nombre del estilo.

## Dónde se guardan los bancos {#where-banks-are-kept}

Cada banco es un archivo en la carpeta `registrations` de la carpeta de
datos de la aplicación (consulta
[Datos y copias de seguridad](data-and-backups.md#where-the-app-keeps-its-files)), con
el nombre del banco y algunas copias de seguridad; solo se escribe un
banco que ha cambiado. Un archivo de banco copiado cuyo banco se llama
igual que otro aparece como *Nombre (2)*. Una posición que no se puede
leer (un archivo editado a mano) se queda vacía y las demás se cargan.
