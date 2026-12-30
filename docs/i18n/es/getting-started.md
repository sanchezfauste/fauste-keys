# Primeros pasos

Fauste Keys convierte un ordenador y un teclado MIDI en un teclado
arreglista: la mano izquierda toca acordes, un estilo toca el
acompañamiento y la mano derecha toca sonidos de bibliotecas SF2, SF3 y
SFZ.

## Instalar {#install}

Descarga un paquete para tu sistema desde la página de
[versiones](https://github.com/sanchezfauste/fauste-keys/releases) del
proyecto. Para otro sistema,
[compílala desde el código fuente](#build-from-source). Cada archivo tiene un
`.sha256` al lado: para comprobar una descarga, ejecuta
`sha256sum -c <file>.sha256` en Linux, o `shasum -a 256 -c <file>.sha256` en
macOS.

### Linux {#linux}

| Paquete | Instalar | Actualizar | Quitar |
|---|---|---|---|
| `.deb` (Debian, Ubuntu) | `sudo apt install ./fauste-keys_<version>_amd64.deb` | instala el `.deb` nuevo de la misma forma | `sudo apt remove fauste-keys` |
| `.rpm` (Fedora, openSUSE) | `sudo dnf install ./fauste-keys-<version>-1.x86_64.rpm` | instala el `.rpm` nuevo | `sudo dnf remove fauste-keys` |
| AppImage (cualquier distribución) | `chmod +x fauste-keys-<version>-x86_64.AppImage` y ejecútala | sustituye el archivo | borra el archivo |
| Paquete Flatpak | `flatpak install --user fauste-keys-<version>-x86_64.flatpak` | instala el paquete nuevo | `flatpak uninstall com.sanchezfauste.FausteKeys` |
| Archivo comprimido | extráelo y ejecuta `fauste-keys` | extrae el nuevo | borra la carpeta |

- **ARM64:** el `.deb`, el `.rpm`, la AppImage y el archivo comprimido
  también existen para ARM64 (`arm64` o `aarch64` en el nombre).
- **AppImage:** si no arranca porque falta FUSE, ejecútala con
  `--appimage-extract-and-run`.
- **Flatpak:** el paquete necesita el runtime de freedesktop de Flathub (`flatpak
  remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo`).
  Lee los archivos de tu carpeta personal, pero no los plugins ni las
  SoundFonts instalados con el sistema: para esos, usa otro paquete.

### Windows {#windows}

Ejecuta `fauste-keys-<version>-x86_64-pc-windows-msvc.msi`. Se instala para
todos los usuarios en *Archivos de programa* y añade una entrada al menú
Inicio. Un instalador más nuevo sustituye la versión instalada;
**Configuración → Aplicaciones** la quita. Si la versión no está firmada,
SmartScreen avisa de un editor desconocido: elige **Más información →
Ejecutar de todas formas**. El `.zip` es una alternativa portable: extráelo
entero y ejecuta `fauste-keys.exe`.

### macOS {#macos}

Abre `fauste-keys-<version>-macos-universal.dmg` y arrastra **Fauste Keys** a
**Aplicaciones**. La misma aplicación funciona en Apple silicon y en Intel
(macOS 11 o posterior). Actualízala de la misma forma; para quitarla,
muévela a la Papelera. Si la versión no está firmada y notarizada, macOS
rechaza el primer arranque:

- macOS 15 y posteriores: abre **Ajustes del Sistema → Privacidad y
  seguridad**, baja hasta el mensaje sobre Fauste Keys y elige **Abrir
  igualmente**.
- macOS 14 y anteriores: haz clic derecho en la aplicación, elige **Abrir**
  y confirma.

macOS pide permiso la primera vez que eliges un micrófono en
**Ajustes › Audio**.

### Compilar desde el código fuente {#build-from-source}

Con una cadena de herramientas de Rust (1.98 o posterior):

```sh
cargo build --release --workspace
cargo run --release -p fk-app
```

La primera orden también compila `fauste-keys-plugin-host`, el programa
auxiliar que ejecuta los plugins CLAP y VST3, junto a la aplicación
(mantén los dos juntos; todos los paquetes llevan ambos); sin él, los instrumentos plugin no arrancan (todo lo demás funciona).

En Linux, la compilación necesita el paquete de desarrollo de ALSA
(`libasound2-dev` en Debian y Ubuntu, `alsa-lib-devel` en Fedora).

`fauste-keys --help` muestra las opciones; `--version` muestra la
versión.

## El primer arranque {#the-first-start}

No suena nada al arrancar la aplicación, ni tras un reinicio o un fallo.
A partir del segundo arranque, el panel
[vuelve tal como lo dejaste](#coming-back).
El primer arranque no tiene estilo. En Linux añade una SoundFont General
MIDI instalada con el sistema, si la hay (en `/usr/share/sounds/sf2` o
`/usr/share/soundfonts`); si no, y en Windows y macOS, tampoco tiene
biblioteca de sonidos:

1. **Conecta el teclado.** Se abren todos los puertos de entrada MIDI, y
   también funciona enchufar un teclado más tarde: los puertos se
   revisan cada dos segundos. El punto **MIDI**, arriba a la derecha de
   la pantalla, se pone
   verde cuando hay un puerto conectado; el punto **Audio** se pone verde
   cuando el dispositivo de audio está sonando, y rojo cuando se ha
   perdido (la aplicación lo vuelve a intentar sola).
2. **Añade una biblioteca de sonidos** (si no se ha encontrado ninguna).
   Haz clic en la tarjeta de **Derecha 1** en la pantalla (su sonido
   muestra «ninguno») y luego en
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

## Volver a empezar donde lo dejaste {#coming-back}

Cierra la aplicación y vuelve a abrirla: está como la dejaste, parada. El
estilo con su tempo, su variación y sus partes silenciadas, la canción
MIDI si había una delante, los sonidos (o el órgano de drawbars), los
volúmenes, las octavas y los arpegiadores de las partes del teclado, la
transposición, el [bucle de acordes](#the-chord-loop) (desactivado) y el
banco de registros. No hace falta guardar nada: lo que cambias se conserva
más o menos un segundo después de dejar de tocar el panel. El inicio y la
parada sincronizados empiezan como digan los ajustes. Si el archivo del
estilo no está (en una unidad que no está conectada, por ejemplo), un
aviso lo dice y vuelve todo lo demás.

Para empezar siempre con el panel vacío, desactiva **Recordar el panel al cerrar la aplicación** en
[Ajustes › Acompañamiento](settings.md#arranger). Para tener varias
configuraciones, usa los [registros](registrations.md).

## Tocar {#playing}

![La pantalla principal: el ala del estilo a la izquierda con Principal B iluminada, la pantalla en el centro con el estilo Pop Ballad, el registro 2 recuperado, un do mayor séptima, el compás y el tiempo, el tempo, las secciones y las tres partes del teclado, el ala de interpretación a la derecha con el banco Friday gig, los pads y el repertorio, el bloque de transporte y la mesa de faders debajo (el bajo bajado), y el teclado en pantalla con el punto de división](../../images/main-screen.png)

- La pantalla principal se distribuye como el panel de un teclado
  arreglista. El **ala del estilo**, a la izquierda, tiene las teclas del
  estilo y de la canción y las teclas de sección; el **ala de
  interpretación**, a la derecha, tiene la grabación, el micrófono, los
  registros, los pads y el repertorio; la **pantalla** está entre las
  dos. Debajo están el **bloque de transporte** (los interruptores,
  INICIO/PARADA, el tempo, la transposición y el bucle de acordes) y la **mesa de faders**; el
  teclado en pantalla ocupa la parte inferior. El panel crece con la
  ventana.
- La **pantalla** reúne el estado del teclado. Su línea superior muestra
  el estilo y su compás, el último [registro](registrations.md)
  recuperado y los puntos MIDI y Audio. A su izquierda están el acorde
  que tocas en letras grandes, el [bucle de acordes](#the-chord-loop)
  cuando lo hay, el compás y el tiempo con una luz por
  tiempo (la primera en naranja), el tempo, la transposición, y la
  sección que suena y la que espera (con una celda por cada sección que
  tiene el estilo). A su derecha, una tarjeta por cada parte del teclado
  muestra su sonido (más abajo). Su línea inferior muestra la entrada del
  [repertorio](setlists.md) y el banco de registros. Los campos nunca se
  mueven cuando cambian sus valores. Mientras una canción MIDI está
  delante, muestra el nombre, el compás, el tiempo y el tempo de la
  canción, y su letra en lugar de las secciones.
- Solo tienen luz las teclas que muestran un estado: una sección, un
  interruptor, un pad, un registro. Las teclas que actúan una vez (los
  presets, las flechas, los pasos) no tienen.
- La **izquierda** del punto de división toca los acordes del
  acompañamiento (y el sonido **Izquierda** cuando está activado); la
  **derecha** toca **Derecha 1**, y **Derecha 2** cuando está activado.
  Arrastra la marca bajo el teclado en pantalla para mover el punto de
  división. Las teclas que mantienes se hunden en el teclado en
  pantalla, como en un piano, y se iluminan en naranja: una tecla que
  golpeas fuerte baja de inmediato, una suave más despacio, y apretar más
  una tecla mantenida (aftertouch, en los teclados que lo envían) la
  hunde un poco más en el fieltro.
- La **rueda de inflexión** a la izquierda del teclado en pantalla
  desafina lo que tocas: hazla rodar arriba o abajo con el ratón, y
  vuelve al centro al soltarla. También sigue la rueda de tu propio
  teclado MIDI.
- **INICIO/PARADA** inicia o detiene el estilo; mientras suena, el botón
  destella en cada tiempo, en naranja en el primer tiempo del compás.
  Con **INICIO SINCRONIZADO** activado, el estilo espera al primer acorde
  que tocas y el botón parpadea al tempo; pulsar **INICIO SINCRONIZADO**
  mientras el estilo suena lo detiene y espera a tu siguiente acorde.
  Con **PARADA SINCRONIZADA** activado, se detiene cuando sueltas la mano
  izquierda.
- **INTRO 1–3**, **PRINCIPAL A–D**, **PAUSA** y **FINAL 1–3** eligen
  secciones. La sección que suena está iluminada y la siguiente parpadea
  al compás; una sección que el estilo no tiene aparece en gris. Con el
  estilo parado, la principal con la que empezará se ilumina tenue.
- Pulsar una **PRINCIPAL** mientras el estilo suena cambia a ella al
  final del compás, sin relleno. **RELLENO A–D** tocan un relleno y luego
  pasan a esa principal: **RELLENO B** mientras suena Principal A rellena
  hacia Principal B; el relleno de la principal que suena la repite. Con
  **RELLENO AUTOMÁTICO** activado, pulsar una PRINCIPAL toca el relleno
  por sí sola, como antes (empieza desactivado; también en
  [Ajustes › Acompañamiento](settings.md#arranger)).
- **GRABAR ACORDES** graba en un [bucle](#the-chord-loop) los acordes que
  tocas, **BUCLE ACORDES** lo toca, y **SECCIÓN** devuelve en el acto la
  sección que suena a su primer tiempo, para volver a entrar con quien
  canta.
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
- **ACMP** activa y desactiva el seguimiento de acordes. Bajo cada una de
  las **partes del estilo** (ritmo, bajo, acordes, pad, frases), **M** la
  silencia (su luz se pone roja) y **S** la pone en solo (azul): mientras
  alguna parte está en solo, solo suenan las partes en solo, y al quitar
  el último solo vuelven las demás. Cargar otro estilo conserva los
  solos; recuperar un [registro](registrations.md) fija sus propios
  silencios y los quita.
- El **fader** de cada parte del estilo muestra el volumen de la parte
  tal como lo fija el estilo, y lo sigue cuando una sección lo cambia.
  Muévelo y tu volumen toma el relevo en esa parte: los cambios de
  volumen del propio estilo ya no le llegan, y se ilumina una línea en
  la cabeza del fader. Cada estilo recuerda sus faders, incluso tras un
  reinicio, y un [registro](registrations.md) también los guarda. Haz
  doble clic en un fader para devolver esa parte al estilo;
  **Restablecer** las devuelve todas. Silenciar una parte y mover su
  fader son cosas distintas: una parte silenciada sigue silenciada sea
  cual sea su fader.
- **TEMPO** `−`/`+` lo cambian en un BPM; **TAP** lo fija a partir de tus
  pulsaciones. **TRANSPOSICIÓN** `−`/`+` mueven todo un semitono. La
  pantalla muestra ambos.
- Todos los faders de la mesa tienen el mismo ancho, con una pequeña
  pantalla debajo que muestra su nombre y su valor. **TECL**, **ESTILO**
  y **GENERAL**, a la derecha de la mesa, son los volúmenes de las partes
  del teclado, del estilo y de toda la salida, en dB. El
  **Restablecer** sobre las partes del teclado devuelve Derecha 1,
  Derecha 2 e Izquierda a su volumen por defecto. Un fader también se
  mueve desde el teclado del ordenador: selecciónalo con Tab, y las
  flechas lo mueven un paso, Re Pág y Av Pág un octavo.
- **FX** en una parte del teclado abre su efecto de inserción: un
  **altavoz rotatorio**, un **amplificador**, un **eco**, una
  **distorsión** o un **phaser**, con sus propios controles y una
  **mezcla**. El botón se ilumina cuando la parte tiene un efecto. El
  altavoz rotatorio gira rápido mientras la rueda de modulación pasa de
  la mitad, o con **Rápido** en el panel o la tecla `R`.
- **Derecha 1**, **Derecha 2** e **Izquierda** tienen cada una una
  tarjeta en la pantalla: el sonido con el icono y el color de su
  familia, y su lugar en la familia (*Piano · 2 / 8*). **◀** y **▶**,
  arriba a la derecha, pasan al sonido anterior y siguiente, de una
  familia a otra, para que puedas probar trompetas una tras otra
  mientras tocas. **OCT** `−`/`+` mueven la parte una octava, **FX** y
  **ARP** abren su efecto y su arpegiador. Una parte desactivada aparece
  atenuada. En la mesa de faders cada parte tiene su fader, y **SÍ**/**NO**
  bajo Derecha 2 e Izquierda las activan y desactivan.
- La **tarjeta** de una parte del teclado abre el selector de
  sonidos. Además de los sonidos de tus bibliotecas, muestra en
  **Plugins** los instrumentos CLAP y VST3 encontrados en Ajustes ›
  Sonido. Un plugin arranca en su propio proceso (la pantalla dice
  *iniciándose* hasta que suena); si falla, o es demasiado lento para el
  audio, la parte vuelve a su sonido de biblioteca y un aviso lo indica.
  Elegir un sonido de biblioteca para la parte lo toca en lugar del
  plugin. Una parte que toca un plugin no tiene FX: el plugin trae sus
  propios efectos, y **Ver** en ese lugar abre la ventana del propio
  plugin (consulta [Instrumentos plugin](sounds.md#plugin-instruments)).
- El selector de sonidos también ofrece el **Órgano de drawbars**, que no
  necesita biblioteca de sonidos. Una parte que lo toca muestra *Órgano
  de drawbars* en su tarjeta, que entonces abre el órgano: nueve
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
  guardan el órgano y el arpegiador, y los dos
  [vuelven](#coming-back) al arrancar la aplicación.
- **PÁNICO** silencia todo de golpe (y detiene un arpegiador retenido).

![El selector de sonidos de Derecha 2: un campo de búsqueda, el órgano de drawbars y los sonidos de las bibliotecas agrupados por familia](../../images/guide/sound-picker.png)

![El órgano de Derecha 1: nueve drawbars de 16′ a 1′, Percusión, Clic de tecla y Vibrato y chorus](../../images/guide/organ.png)

![El arpegiador de Derecha 1: el interruptor, Retener, el patrón, la figura, Octavas, Duración, Swing y Velocidad](../../images/guide/arpeggiator.png)

## El bucle de acordes {#the-chord-loop}

Graba una vez los acordes de un tema y deja que den vueltas mientras las
dos manos tocan la melodía.

1. Con el estilo sonando, pulsa **GRABAR ACORDES**. Su luz parpadea hasta
   el siguiente compás, donde empieza la grabación con el acorde que esté
   sonando. Con el estilo parado, o en una intro, espera al primer compás
   de una principal.
2. Toca los acordes. La línea bajo el acorde, en la pantalla, cuenta los
   compases. Un acorde tocado un poco antes o después se mueve a la
   corchea más cercana.
   Pulsar **GRABAR ACORDES** otra vez mientras aún parpadea la cancela.
3. Pulsa **GRABAR ACORDES** o **BUCLE ACORDES** en el último compás. Al
   final de ese compás empieza el bucle desde su primer acorde.

Mientras suena el bucle:

- La mano izquierda está libre: sus teclas no cambian el acorde, y
  soltarlas no detiene el estilo con PARADA SINCRONIZADA activado. El
  sonido **Izquierda** suena por debajo del punto de división si está
  activado; si no, los sonidos de la mano derecha suenan en todo el
  teclado.
- La pantalla muestra el compás, la longitud y el acorde siguiente:
  `BUCLE 3/8 → F`.
- Las principales, los rellenos y la pausa cambian como siempre. Un final
  suena sobre el primer acorde, y una intro también.
- Transponer mueve también el bucle.

**BUCLE ACORDES** desactiva el bucle en el acto, y el último acorde se
queda hasta que tocas otro; si lo pulsas otra vez, el bucle empieza en el
siguiente compás. Si el estilo se para, el bucle espera, parpadeando, y
empieza desde su primer acorde con la siguiente principal. Nunca inicia el
estilo.

Si paras el estilo o tocas un final mientras grabas, se conservan los
compases enteros que has grabado y el bucle se queda desactivado. Una
grabación dura 64 compases como máximo (`chord_loop.max_bars` en
`config.json`, donde `chord_loop.quantise` fija a qué se ajustan los
acordes).
Una nueva sustituye al bucle: para conservar un bucle con su tema,
guárdalo en un [registro](registrations.md#the-chord-loop). Pulsar
**GRABAR ACORDES** mientras suena un bucle lo desactiva, para que la mano
izquierda dé los acordes del nuevo.

Las tres teclas se pueden asignar a un pedal, a un control MIDI o a una
tecla del ordenador en [Ajustes › Controles](settings.md#controls).

## Tocar sin teclado MIDI {#playing-without-a-midi-keyboard}

- **Con el ratón**: pulsa una tecla del teclado en pantalla para tocarla
  y arrastra por las teclas para deslizarte. Cuanto más abajo pulses en
  la tecla, más fuerte suena. Las teclas tocan como las de un teclado
  MIDI: la izquierda del punto de división toca los acordes del
  acompañamiento.
- **Con el teclado del ordenador**: activa **Teclado del ordenador**
  en la barra de estado de abajo. La fila central toca las teclas blancas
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

El espacio inicia y detiene el estilo, F1–F4 eligen la variación y Escape
lo silencia todo. En [Teclado](keyboard.md) están todos.

## Dónde guarda la aplicación sus archivos {#where-the-app-keeps-its-files}

En una sola carpeta de tu usuario: consulta
[Datos y copias de seguridad](data-and-backups.md#where-the-app-keeps-its-files).

## Acerca de {#about}

El botón de información, arriba a la derecha junto al engranaje, abre la
ventana Acerca de: la versión, el autor y el enlace del proyecto, el
copyright, la licencia, un breve aviso legal y las licencias de las
fuentes y los iconos incluidos. **Cerrar** o Escape la cierran.

![La ventana Acerca de: la versión, el autor con el enlace del proyecto, el copyright, la licencia, el aviso legal y los componentes incluidos](../../images/guide/about.png)
