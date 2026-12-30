# Repertorios y modo escenario

Un repertorio pone los registros y las canciones MIDI en el orden en que
los tocas en una actuación, cada uno con una nota (una tonalidad, una
cejilla, un recordatorio). Con un pedal asignado a «Siguiente canción del
repertorio», puedes tocar toda la actuación sin tocar el ordenador.

## Las teclas del repertorio {#the-setlist-keys}

**REPERTORIO**, abajo del ala de interpretación, tiene dos flechas y
**REPERTORIOS…**; la línea inferior de la pantalla muestra el
repertorio en uso y su canción actual.

- **◀ / ▶** van a la canción anterior o siguiente. Cada una selecciona el
  banco de la canción y recupera su registro (consulta
  [registros](registrations.md)), así que el estilo, los sonidos y los
  ajustes cambian a la vez. Si el estilo está sonando sigue sonando, y el
  nuevo estilo entra en la siguiente barra de compás.
- Las canciones cuyo banco ya no está, o cuya posición está vacía u
  oculta (más allá de los registros por banco), aparecen en gris y se
  saltan; elegir una no hace nada.
- En la última canción, Siguiente se queda donde está; en la primera,
  también Anterior. La lista no da la vuelta.

## Editar repertorios {#editing-setlists}

![La ventana Repertorios: el repertorio Friday y sus cinco entradas, cada una con una nota, y los botones para moverlas y quitarlas](../../images/guide/setlists.png)

**Repertorios…** abre una ventana:

- elige el repertorio en uso, o crea uno con **Nuevo repertorio**;
- cámbiale el nombre en **Nombre del repertorio**;
- cada entrada muestra su banco, su posición y el nombre del registro (en
  gris cuando no se encuentra), o, para una canción, *Canción:* y el
  nombre de su archivo; un campo de nota, un botón de texto (Aa) que abre
  un campo más grande para la letra, los acordes o los avisos de la
  canción, y botones para subirla, bajarla o quitarla;
- **Añadir el registro actual** añade al final el registro que
  recuperaste por última vez; **Añadir la canción actual** añade la
  canción MIDI cargada (ir a ella la carga parada y delante, conservando
  los sonidos del teclado; una canción cuyo archivo ya no está se salta).

El repertorio en uso se recuerda al reiniciar la aplicación.

## Modo escenario {#stage-mode}

![El modo escenario: la nota de la entrada del repertorio en letra grande, la entrada siguiente, el acorde, el tempo y el compás, el transporte y la letra de la canción, y el repertorio](../../images/guide/stage.png)

**F11**, o **Ajustes › Interfaz › Modo escenario (pantalla completa)**,
pasa a la vista de escenario (desde los ajustes, aparece al volver a la
pantalla principal). La ventana pasa a pantalla completa y muestra:

- la canción actual en letra grande (su nota, si no el nombre de su
  registro o el nombre del archivo de su canción MIDI), y la siguiente;
- botones grandes de Inicio/Parada, Principal A–D, Relleno y Pausa (con
  una [canción MIDI](songs.md) delante: el transporte y la posición de la
  canción, y su letra en grande);
- el acorde, el tempo y el compás, y el
  [bucle de acordes](getting-started.md#the-chord-loop) cuando lo hay;
- el repertorio, con la canción actual marcada, y a su lado el texto de
  la entrada actual, grande y desplazable (su tamaño sigue a **Tamaño de
  la letra en el escenario** en los ajustes de la interfaz); la letra
  propia de una canción MIDI ocupa su lugar mientras la canción está
  delante.

Todo lo demás se oculta. **F11** o **Salir del modo escenario** vuelven
a la pantalla normal. Escape sigue siendo Pánico. El modo escenario es un
ajuste, así que la aplicación vuelve a abrirse en él si sales estando en
él.

## Teclas y controles {#keys-and-controls}

| Tecla | Acción |
|---|---|
| . (punto) | Siguiente canción del repertorio |
| , (coma) | Canción anterior del repertorio |
| F11 | Activar o desactivar el modo escenario |

Siguiente, Anterior, las canciones 1–16 del repertorio y el modo
escenario también se pueden asignar a un control MIDI, a un pedal o a
otra tecla en **Ajustes › Controles**.

## Dónde se guardan los repertorios {#where-setlists-are-kept}

Cada repertorio es un archivo en la carpeta `setlists` de la carpeta de
datos de la aplicación (consulta
[Datos y copias de seguridad](data-and-backups.md#where-the-app-keeps-its-files)), con
algunas copias de seguridad. Una entrada que no se puede leer se deja
fuera y las demás se cargan.
