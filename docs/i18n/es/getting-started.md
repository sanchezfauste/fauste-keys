# Primeros pasos

Fauste Keys convierte un ordenador y un teclado MIDI en un teclado
arreglista: la mano izquierda toca acordes, un estilo toca el
acompañamiento y la mano derecha toca sonidos de bibliotecas SF2, SF3 y
SFZ.

## Compilar y ejecutar {#build-and-run}

Fauste Keys está en una fase temprana de desarrollo y todavía no tiene
paquetes. Con una cadena de herramientas de Rust (1.98 o posterior):

```sh
cargo build --release --workspace
cargo run --release -p fk-app
```

La primera orden también compila `fauste-keys-plugin-host`, el programa
auxiliar que ejecuta los plugins CLAP y VST3, junto a la aplicación; sin
él, los instrumentos plugin no arrancan (todo lo demás funciona).

En Linux, la compilación necesita el paquete de desarrollo de ALSA
(`libasound2-dev` en Debian y Ubuntu, `alsa-lib-devel` en Fedora).

`fauste-keys --help` muestra las opciones; `--version` muestra la
versión.

## El primer arranque {#the-first-start}

No suena nada al arrancar la aplicación, ni tras un reinicio o un fallo.
El primer arranque no tiene estilo. En Linux añade una SoundFont General
MIDI instalada con el sistema, si la hay (en `/usr/share/sounds/sf2` o
`/usr/share/soundfonts`); si no, y en Windows y macOS, tampoco tiene
biblioteca de sonidos:

1. **Conecta el teclado.** Se abren todos los puertos de entrada MIDI, y
   también funciona enchufar un teclado más tarde: los puertos se
   revisan cada dos segundos. El punto **MIDI** de la cabecera se pone
   verde cuando hay un puerto conectado; el punto **Audio** se pone verde
   cuando el dispositivo de audio está sonando, y rojo cuando se ha
   perdido (la aplicación lo vuelve a intentar sola).
2. **Añade una biblioteca de sonidos** (si no se ha encontrado ninguna).
   Haz clic en el sonido de **Derecha 1** (muestra «ninguno») y luego en
   **Añadir bibliotecas de sonidos…** (las siguientes se añaden en
   [Ajustes › Sonido](settings.md#sound)), y elige uno o varios archivos
   `.sf2`, `.sf3` o `.sfz`. Una SoundFont General MIDI es el mejor
   comienzo: los estilos piden sonidos General MIDI, y el mapa de sonidos
   encuentra el sonido más parecido para todo lo demás
   ([dónde encontrar una](sounds.md)). Las bibliotecas se cargan en
   segundo plano; la barra de estado indica cuándo no se ha podido cargar
   un archivo, y por qué.
3. **Elige un sonido** para cada parte en la misma ventana: los sonidos
   se agrupan por familia (Piano, Órgano, Cuerda…), las baterías aparte,
   y el campo de búsqueda los filtra.
4. **Abre un estilo** con el botón **Estilo** (o la tecla **L**), que abre
   la [biblioteca](library.md) en los estilos (el botón **Canción** o la
   **M** la abre en las [canciones MIDI](songs.md)): añade una vez las
   carpetas que contienen tus estilos y canciones, y luego busca y carga.
   **Abrir archivo…** abre allí un solo archivo de estilo (`.sty`,
   `.prs`, `.sst`, `.bcs`, `.pst`, `.pcs`). Se iluminan las secciones que
   tiene el estilo.

## Tocar {#playing}

![La pantalla principal: el estilo Pop Ballad tocando Principal B sobre un acorde de do mayor séptima, la barra de registros con el banco Friday gig, la línea del repertorio, las partes del teclado y el teclado en pantalla con el punto de división](../../images/main-screen.png)

- La **izquierda** del punto de división toca los acordes del
  acompañamiento (y el sonido **Izquierda** cuando está activado); la
  **derecha** toca **Derecha 1**, y **Derecha 2** cuando está activado.
  Arrastra la marca bajo el teclado en pantalla para mover el punto de
  división.
- **INICIO/PARADA** inicia o detiene el estilo; mientras suena, el botón
  destella en cada tiempo, en naranja en el primer tiempo del compás.
  Con **INICIO SINCRONIZADO** activado, el estilo espera al primer acorde
  que tocas y el botón parpadea al tempo; pulsar **INICIO SINCRONIZADO**
  mientras el estilo suena lo detiene y espera a tu siguiente acorde.
  Con **PARADA SINCRONIZADA** activado, se detiene cuando sueltas la mano
  izquierda.
- **INTRO 1–3**, **PRINCIPAL A–D**, **RELLENO**, **PAUSA** y **FINAL 1–3**
  eligen secciones. La sección que suena está iluminada y la siguiente
  parpadea al compás; una sección que el estilo no tiene aparece en gris.
- **ARMONÍA** añade notas del acorde bajo cada nota de Derecha 1, o un
  eco; el tipo se elige en
  [Ajustes › Acompañamiento](settings.md#arranger) y se guarda en los
  registros.
- **PAD 1–4** tocan frases MIDI cortas sobre la música: cada pad toca su
  frase una vez (o una y otra vez, si está puesto en repetición),
  trasladada al acorde que mantienes. Mientras el estilo suena, un pad
  empieza en el siguiente tiempo; al pulsarlo otra vez se detiene al
  final del compás, y el botón de parada los detiene todos. Asigna a
  cada pad un archivo MIDI en
  [Ajustes › Acompañamiento](settings.md#arranger); escribe la frase en
  do mayor y seguirá cualquier acorde.
- **PRESET 1–4** preparan las partes del teclado como sugiere el estilo:
  el sonido y el volumen de cada parte, con el acompañamiento activado.
  Las partes que suenan se quedan como las tengas. Solo se habilitan los
  presets que tiene el estilo cargado, y nada cambia hasta que pulsas
  uno. También se pueden asignar a un pedal o una tecla en
  [Ajustes › Controles](settings.md#controls).
- **ACMP** activa y desactiva el seguimiento de acordes. Las **partes del
  estilo** (ritmo, bajo, acordes, pad, frases) se pueden silenciar una a
  una.
- **Tempo** `−`/`+` lo cambian en un BPM; **Tap** lo fija a partir de tus
  pulsaciones. **Transposición** `−`/`+` mueven todo un semitono.
- Los volúmenes de las partes del teclado, del estilo y de toda la salida
  están en la franja central.
- **FX** en una parte del teclado abre su efecto de inserción: un
  **altavoz rotatorio**, un **amplificador**, un **eco**, una
  **distorsión** o un **phaser**, con sus propios controles y una
  **mezcla**. El botón se ilumina cuando la parte tiene un efecto. El
  altavoz rotatorio gira rápido mientras la rueda de modulación pasa de
  la mitad, o con **Rápido** en el panel o la tecla `R`.
- El **botón de sonido** de una parte del teclado abre el selector de
  sonidos. Además de los sonidos de tus bibliotecas, muestra en
  **Plugins** los instrumentos CLAP y VST3 encontrados en Ajustes ›
  Sonido. Un plugin arranca en su propio proceso (el botón dice
  *iniciándose* hasta que suena); si falla, o es demasiado lento para el
  audio, la parte vuelve a su sonido de biblioteca y un aviso lo indica.
  Elegir un sonido de biblioteca para la parte lo toca en lugar del
  plugin. Una parte que toca un plugin no tiene FX: el plugin trae sus
  propios efectos, y **Ver** en ese lugar abre la ventana del propio
  plugin (consulta [Instrumentos plugin](sounds.md#plugin-instruments)).
- El selector de sonidos también ofrece el **Órgano de drawbars**, que no
  necesita biblioteca de sonidos. Una parte que lo toca muestra *Órgano
  de drawbars* en su botón de sonido, que entonces abre el órgano: nueve
  **drawbars** de 16′ a 1′ (de 0 a 8 cada una), **Percusión** (2.º o 3.er
  armónico, rápida o lenta, suave), que solo suena en la primera nota de
  una frase ligada, **Clic de tecla**, y **Vibrato y chorus** con tres
  profundidades. **Elegir otro sonido…** vuelve al selector. Combínalo
  con el altavoz rotatorio de FX. Los controles MIDI pueden mover las
  drawbars (Ajustes › Controles, *Drawbar del órgano*).
- **ARP** en Derecha 1 y Derecha 2 abre el **arpegiador** de la parte:
  activado, las teclas que mantienes en esa parte suenan una tras otra
  (arriba, abajo, arriba-abajo, abajo-arriba, como se toca, aleatorio o
  el acorde entero) con la **figura** elegida, de 1/4 a 1/32 con
  tresillos, siguiendo el tempo del estilo, o el de la canción mientras
  suena una. **Octavas** lo extiende por 1–4 octavas, **Duración** fija
  cuánto dura cada nota, **Swing** retrasa cada segundo paso y
  **Retener** lo mantiene sonando después de soltar hasta que pulsas
  teclas nuevas. La velocidad es la que tocas o una fija. Derecha 1 no
  toca armonía mientras su arpegiador está activado. Desactivar la parte
  lo detiene. El botón se ilumina cuando está activado. Los registros
  guardan el órgano y el arpegiador; los dos están desactivados al
  arrancar la aplicación.
- **PÁNICO** silencia todo de golpe (y detiene un arpegiador retenido).

![El selector de sonidos de Derecha 2: un campo de búsqueda, el órgano de drawbars y los sonidos de las bibliotecas agrupados por familia](../../images/guide/sound-picker.png)

![El órgano de Derecha 1: nueve drawbars de 16′ a 1′, Percusión, Clic de tecla y Vibrato y chorus](../../images/guide/organ.png)

![El arpegiador de Derecha 1: el interruptor, Retener, el patrón, la figura, Octavas, Duración, Swing y Velocidad](../../images/guide/arpeggiator.png)

## Tocar sin teclado MIDI {#playing-without-a-midi-keyboard}

- **Con el ratón**: pulsa una tecla del teclado en pantalla para tocarla
  y arrastra por las teclas para deslizarte. Cuanto más abajo pulses en
  la tecla, más fuerte suena. Las teclas tocan como las de un teclado
  MIDI: la izquierda del punto de división toca los acordes del
  acompañamiento.
- **Con el teclado del ordenador**: activa **Teclado del ordenador**
  encima del teclado en pantalla. La fila central toca las teclas blancas
  desde el do central (A S D F G H J K L ; '), la fila de encima las
  negras (W E T Y U O P); **Z** y **X** bajan y suben una octava, y la
  octava se muestra junto al interruptor. Mientras está activado, los
  atajos de esas letras (S, J, K, L) descansan; las teclas de función,
  las flechas, el espacio y los dígitos siguen funcionando. La
  aplicación recuerda el interruptor.
- Las notas mantenidas cuando la ventana pierde el foco, o cuando el modo
  escenario o los ajustes ocultan el teclado, se sueltan.

La barra de estado muestra las voces que suenan, la carga de proceso, la
latencia y los cortes de audio (xruns), los sonidos que el mapa de
sonidos ha tenido que sustituir y los archivos que no se han cargado.

## Pedales {#pedals}

El pedal de resonancia (controlador 64) funciona como en cualquier
teclado. El pedal suave pasa a la siguiente variación y el pedal
tonal inicia y detiene el estilo;
[Ajustes › Controles](settings.md#controls) los cambia y asigna
cualquier otro pedal, tecla o control.

## Atajos del teclado del ordenador {#computer-keyboard-shortcuts}

| Tecla | Acción |
|---|---|
| Espacio | Inicio/Parada (de la canción cuando está delante, consulta [Canciones MIDI](songs.md)) |
| F1–F4 | Principal A–D |
| F5 | Relleno |
| F6 | Pausa |
| F7 | Intro 1 |
| F8 | Final 1 |
| F9 | Marcar tempo |
| ↑ / ↓ | Subir / bajar el tempo (la proporción de tempo de la canción cuando está delante) |
| → / ← | Transponer arriba / abajo |
| Escape | Pánico |
| L | Abrir la biblioteca en los estilos |
| M | Abrir la biblioteca en las canciones |
| Inicio | Parar la canción MIDI |
| J / K | Compás anterior / siguiente de la canción MIDI |
| 1–8 | Registro 1–8 del banco seleccionado |
| Re Pág / Av Pág | Banco de registros anterior / siguiente |
| S | Modo guardar (el siguiente registro guarda) |
| . / , | Canción siguiente / anterior del repertorio |
| F11 | Activar o desactivar el modo escenario |
| R | Altavoz rotatorio lento / rápido |

Los atajos no hacen nada mientras escribes en un campo de texto, mientras
está abierta la ventana Acerca de, la biblioteca o la ventana del nombre
del registro (Escape la cierra), mientras está abierta la ventana
Repertorios (ciérrala con su ✕), o en los ajustes (Escape vuelve). Se
cambian en [Ajustes › Controles](settings.md#controls).

## Dónde guarda la aplicación sus archivos {#where-the-app-keeps-its-files}

| Sistema | Carpeta |
|---|---|
| Linux | `~/.local/share/fauste-keys` |
| Windows | `%APPDATA%\fauste-keys\data` |
| macOS | `~/Library/Application Support/fauste-keys` |

La carpeta contiene `config.json` (todos los ajustes), `soundmap.json`
(las sustituciones de sonidos), `favourites.json` (los estilos
favoritos), `registrations/` (un archivo por banco de registros) y
`setlists/` (un archivo por repertorio), cada uno con algunas copias de
seguridad, `library.sqlite` (el índice de la biblioteca, que se
reconstruye si se borra), `window.ron` (el tamaño y la posición de la
ventana), `Recordings/` (tus [grabaciones](recording.md)) y `logs/` (el
registro de la aplicación, y un informe de fallo si la interfaz falla
alguna vez). Si la variable de entorno `FAUSTE_KEYS_HOME` apunta a otra
carpeta, la aplicación arranca con un estado aparte allí.

Si la interfaz tiene algún error, la música sigue sonando y una franja
ofrece **Reiniciar interfaz**.

## Acerca de {#about}

El botón de información, arriba a la derecha junto al engranaje, abre la
ventana Acerca de: la versión, el autor y el enlace del proyecto, el
copyright, la licencia, un breve aviso legal y las licencias de las
fuentes y los iconos incluidos. **Cerrar** o Escape la cierran.

![La ventana Acerca de: la versión, el autor con el enlace del proyecto, el copyright, la licencia, el aviso legal y los componentes incluidos](../../images/guide/about.png)
