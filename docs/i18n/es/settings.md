# Ajustes

El botón del engranaje, arriba a la derecha, abre los ajustes; **Volver**,
el engranaje o Escape vuelven a la pantalla principal (con una lista
abierta, Escape cierra antes la lista; en Controles, primero cancela un
control o una tecla que se está aprendiendo y responde Mantener en la
ventana Mover / Mantener). Mientras los ajustes están abiertos, los
atajos del teclado del ordenador están desactivados, pero el teclado MIDI
y los pedales siguen tocando. Cada cambio se guarda solo.

Cada página agrupa sus ajustes en tarjetas con título, unas al lado de
otras en una ventana grande y una debajo de otra en una estrecha.

La mayoría de los ajustes se aplican en el acto. Tres dimensionan el
motor de sonido, se aplican en el siguiente arranque y lo indican a su
lado: la frecuencia de muestreo, el tamaño del búfer y el número máximo
de voces.

## Audio {#audio}

![Ajustes, Audio: el sistema y el dispositivo de audio, la frecuencia de muestreo y el tamaño del búfer que se aplican en el siguiente arranque, Aplicar y reiniciar el audio, el estado, la latencia, la prioridad de tiempo real y los cortes, y el micrófono](../../images/guide/settings-audio.png)

- **Sistema de audio** y **Dispositivo de audio**: la capa de audio del
  sistema y la salida por la que sonar. «Por defecto» sigue la elección
  del sistema. Las listas se leen al abrir la pestaña; **Actualizar** las
  vuelve a leer (después de enchufar una interfaz de audio, por ejemplo).
- **Aplicar y reiniciar el audio** cambia al sistema y al dispositivo
  elegidos sin salir. Mientras se abre el dispositivo, el estilo conserva
  su posición; si el dispositivo no se puede abrir, el estado lo indica y
  la aplicación sigue intentándolo, y elegir otro dispositivo devuelve el
  sonido. Reiniciar también vuelve a intentar un dispositivo que se
  rechazó porque cambió su frecuencia de muestreo; si solo suena a otra
  frecuencia, el estado la indica: elígela en **Frecuencia de muestreo** y
  reinicia la aplicación. A un dispositivo que tarda unos segundos en
  despertar se le da tiempo antes de darlo por perdido.
- **Frecuencia de muestreo** y **Tamaño del búfer** (siguiente
  arranque). Un búfer más pequeño reduce el retardo entre una tecla y su
  sonido y exige más al ordenador; 128 muestras es un buen comienzo.
- **Estado**, **Latencia de salida** (la longitud del búfer en
  milisegundos), **Prioridad de tiempo real** (si el sistema ha dado
  prioridad al hilo de audio) y **Cortes (xruns)** (cortes desde el
  arranque).
- **Micrófono**, su canal y la cadena de voz (ganancia, corte de graves,
  compresor, eco, reverberación y chorus): consulta
  [Cantar a través de la aplicación](microphone.md).

## MIDI {#midi}

![Ajustes, MIDI: los puertos de entrada, la respuesta a la pulsación y su curva, el puerto de salida MIDI, qué se le envía, y el eco local](../../images/guide/settings-midi.png)

- **Puertos de entrada**: todos los puertos, o solo los marcados. Un
  puerto que no está enchufado se queda en la lista, marcado «(no
  conectado)», y se abre cuando vuelve.
- **Respuesta a la pulsación**: con qué fuerza hay que tocar una tecla.
  *Suave* suena más fuerte con un toque ligero, *Dura* necesita uno más
  firme, *Fija* toca todas las notas con una misma velocidad. El
  pequeño gráfico muestra la curva: la velocidad tocada en horizontal, la
  que suena en vertical.
- **Puerto de salida MIDI**: adonde la aplicación envía MIDI para
  controlar un módulo de sonido externo u otro programa. Un puerto que no
  está enchufado aparece marcado «(no conectado)» y se abre cuando vuelve.
- **Teclado / Acompañamiento / Canción a la salida**: para cada grupo,
  *No se envía*, *Se envía y se oye aquí* (el módulo toca junto con la
  aplicación) o *Solo a la salida* (la aplicación calla ese grupo y lo
  toca el módulo). El teclado sale por los canales 1–4 (sus partes) y
  5–8 (los pads), el acompañamiento por sus canales de estilo 9–16, y una
  canción por sus propios canales 1–16: envía la canción o el teclado a
  un módulo, no los dos. Quitar un grupo de la salida, cambiar el puerto
  o salir envía «todas las notas fuera» y levanta el pedal de resonancia
  en todos los canales del puerto, para que nada se quede sonando allí.
- **Eco local**: envía la entrada de tu teclado al puerto de salida tal
  como la tocas (antes de divisiones, octavas y transposición), por su
  propio canal. Si el teclado también se envía a la salida, el módulo oye
  lo que tocas dos veces: usa uno u otro.

Los pedales, los controles y las teclas del ordenador se configuran en
**Controles**.

## Controles {#controls}

![Ajustes, Controles: el umbral, la histéresis y el antirrebote de conmutación, Restablecer todo, y cada acción con su control MIDI y su tecla del ordenador, con los botones para aprenderlos, quitarlos y restablecerlos](../../images/guide/settings-controls.png)

- **Umbral de conmutación**, **Histéresis de conmutación**, **Antirrebote
  (ms)**: cómo cuenta una pulsación un pedal o un control usado como
  interruptor. Se activa en el umbral, se desactiva por debajo del umbral
  menos la histéresis, y una pulsación que llega antes del tiempo de
  antirrebote tras una liberación es un rebote y se ignora.
- **Restablecer todo** recupera los controles y las teclas de fábrica: el
  pedal suave para la siguiente variación, el pedal tonal para
  Inicio/Parada, y las teclas de
  [Teclado](keyboard.md).
- Después, una línea por acción: su control MIDI y su tecla del
  ordenador, o «–». Para cada uno, el botón de la diana o del teclado lo
  **aprende** (pulsa a continuación el pedal, el control, la tecla MIDI o
  la tecla del ordenador; Escape o **Cancelar** dejan de esperar; las
  teclas con Ctrl, Alt o Comando no se aprenden), el botón de la papelera
  lo quita, y el último botón **restablece** la acción a su control y su
  tecla por defecto. Una acción tiene un control y una tecla, y un control
  o una tecla una acción: si lo que aprendes o restableces pertenece a
  otra acción, una ventana pregunta si quieres **Mover** o
  **Mantener** las cosas como están. Salir de la pestaña o de los ajustes detiene
  cualquier aprendizaje.
- Las nueve acciones **Drawbar del órgano** siguen el valor de un control
  en lugar de una pulsación: asigna un deslizador o un potenciómetro a
  cada una, y al moverlo fija esa drawbar (0–8) en todas las partes que
  tocan el órgano de drawbars.
- Las acciones de **volumen** también siguen el valor de un control: una
  por cada parte del teclado (Derecha 1, Derecha 2, Izquierda), cada
  parte del estilo y cada canal de la canción. Asigna un fader a una y
  moverá el fader de la pantalla; en una parte del estilo o un canal de
  la canción toma el relevo al volumen del archivo, como al mover el
  fader con el ratón.

## Acompañamiento {#arranger}

![Ajustes, Acompañamiento: el modo y la ventana de acordes, el punto de división, el tipo y el volumen de la armonía, los cuatro pads, el punto de relleno tardío, las pulsaciones para marcar el tempo, los registros por banco y los interruptores del acompañamiento](../../images/guide/settings-arranger.png)

- **Modo de acordes**: *Un dedo*, el de por defecto (una tecla toca un
  acorde mayor; una tecla blanca a su izquierda lo hace séptima, una
  negra menor, las dos menor séptima; un acorde tocado completo también
  se lee, así que do-mi-sol es do), *Digitado* (toca el acorde) o
  *Teclado completo* (toca el acorde en cualquier lugar, con las dos
  manos juntas: la división se ignora mientras el acompañamiento está
  activado, y todas las teclas suenan con las partes de la mano derecha;
  se lee un acorde nuevo cuando pulsas al menos tres notas distintas a la
  vez, así que una nota de la melodía sobre un acorde mantenido nunca lo
  cambia).
- **Ventana de acordes (ms)**: en los modos de un dedo y de teclado
  completo, cuánto tiempo después de pulsar la última tecla se lee el
  acorde, para que un acorde pulsado a lo largo de unos milisegundos se
  lea una sola vez y el acompañamiento no tartamudee pasando por otros
  acordes por el camino (0–500, 50 por defecto). En el modo de un dedo,
  una tríada completa se lee en el acto. Mientras se lee un acorde, las
  notas del bajo y de los acordes que tocaban en ese momento lo esperan,
  nunca la batería, así que un acorde tocado a tiempo suena bien desde su
  primera nota.
- **Acorde tardío (ms)**: cuando cambias de acorde un momento después del
  tiempo, las notas que acaban de empezar vuelven a sonar con el acorde
  nuevo en lugar de deslizarse hasta él o callarse. Es cuánto antes de tu
  primera tecla pueden haber empezado (0–500, 80 por defecto; 0 lo
  desactiva).
- **Punto de división**: la tecla más grave de la zona de la mano
  derecha (también se arrastra en el teclado en pantalla).
- Debajo, los interruptores para mantener el acorde al soltar la mano
  izquierda y para la inversión del bajo (la tecla más grave de la zona
  de acordes es la nota del bajo).
- **Tipo de armonía**: lo que el interruptor ARMONÍA añade a cada nota de
  Derecha 1 mientras se mantiene un acorde: **Dúo** (la nota del acorde
  más cercana por debajo), **Trío** (las dos más cercanas, ninguna igual
  a la de la melodía), **Bloque** (el acorde cerrado bajo la melodía,
  hasta tres notas), **Octava** (la nota una octava más abajo) o **Eco**
  (cada nota se repite mientras se mantiene, cada vez más suave, al tempo
  del estilo; no necesita acorde). En el modo de teclado completo solo
  reciben armonía las teclas a partir del punto de división.
- **Volumen de la armonía (%)**: lo fuertes que suenan las notas añadidas
  frente a la melodía (0–100, 80 por defecto).
- **Repeticiones del eco** y **Separación del eco**: con Eco, cuántas
  repeticiones (1–8, 3 por defecto) y a qué distancia (negra, corchea,
  tresillo de corcheas o semicorchea; una corchea por defecto).
- **Pad 1–4**: el archivo MIDI de cada pad de frases (**Elegir…**,
  **Quitar**), si está activado **Repetir** y si lo está **Seguir el acorde** (activado por
  defecto; desactívalo para una frase que deba sonar como está escrita).
  Un pad toca el primer canal de su archivo que tiene notas, con el
  sonido de ese canal.
- **Rellenos y tempo**: el **punto de relleno tardío** es hasta qué punto
  del compás puede empezar todavía un relleno (uno pedido más tarde espera
  al compás siguiente); las **pulsaciones para marcar el tempo**; y los
  interruptores para un relleno al cambiar de variación (*relleno
  automático*, desactivado por defecto, también **RELLENO AUTOMÁTICO** en
  el panel; una configuración guardada por una versión anterior lo
  mantiene activado), para mantener el tempo al cargar otro estilo y para
  que marcar el tempo con el estilo parado lo inicie.
- **Parada**: parada sincronizada, y parar toca el final.
- **Registros por banco**: cuántas posiciones muestran los registros
  (1–16, 8 por defecto). Reducirlo oculta posiciones; no borra
  lo que contienen.
- **Recordar el panel al cerrar la aplicación** (activado por defecto): el
  siguiente arranque recupera el estilo, el tempo, los volúmenes y el
  resto del panel, parado
  ([Volver a empezar donde lo dejaste](getting-started.md#coming-back)).
  Desactivado, la aplicación arranca sin estilo y con el panel en sus
  valores por defecto; los sonidos se conservan en los dos casos.

## Sonido {#sound}

![Ajustes, Sonido: las bibliotecas de sonidos, los instrumentos plugin, los sonidos del estilo sustituidos, las voces y los efectos](../../images/guide/settings-sound.png)

- **Dónde encontrar sonidos** abre en tu navegador
  [la guía para encontrar mejores sonidos](sounds.md).
- **Bibliotecas de sonidos**: cada archivo cargado con su número de
  sonidos, la memoria que ocupan sus muestras y sus avisos, y un botón
  para quitarlo. **Añadir bibliotecas de sonidos…** añade archivos
  `.sf2`, `.sf3` o `.sfz`. Un sonido de estilo viene de la primera
  biblioteca que lo tiene, en el orden en que se añadieron: añade primero
  la SoundFont General MIDI. Los instrumentos SFZ tocan sus
  articulaciones: fundidos por velocidad y por tecla, muestras de
  liberación (que esperan al pedal de resonancia, como en un piano),
  muestras con el pedal pisado, muestras de legato y de primera nota, y
  límites de voces. Las muestras WAV grandes (como un piano de cola
  muestreado) se leen del disco mientras suenan: solo su primer segundo,
  más o menos, se queda en memoria, así que se carga una biblioteca de
  varios GB. La línea de memoria de muestras muestra cuánto del límite
  (`limits.max_sample_memory_bytes`) se usa.
- **Instrumentos plugin (CLAP, VST3)**: las carpetas en las que se buscan
  instrumentos plugin CLAP y VST3 además de las carpetas CLAP y VST3 del
  propio sistema (y las que nombra `CLAP_PATH`). **Añadir carpeta de
  plugins…** añade una; el botón de la papelera la quita. **Volver a
  buscar plugins** busca instrumentos en segundo plano, cada archivo de
  plugin en un proceso propio, así que uno que falla simplemente se deja
  fuera; la línea de debajo dice cuántos se han encontrado. La lista se
  conserva entre ejecuciones (`plugins.json`) y aparece en el selector de
  sonidos en **Plugins**.
- **Voces máximas** (siguiente arranque), y los tipos de
  **Reverberación** y **Chorus**.
- **Sonidos del estilo sustituidos**: los sonidos que ha pedido un estilo
  y que no tiene ninguna biblioteca, y lo que suena en su lugar. **Elegir
  sonido…** abre el selector de sonidos; el sonido elegido suena para esa
  petición a partir de entonces, en todos los estilos, y se guarda en
  `soundmap.json`.

## Biblioteca {#library}

![Ajustes, Biblioteca: las carpetas de la biblioteca, Añadir una carpeta…, Volver a explorar y la cuenta de archivos indexados](../../images/guide/settings-library.png)

- Las **carpetas** que indexa la biblioteca (estilos y canciones MIDI),
  cada una con un botón para quitarla, y **Añadir una carpeta…**. Se
  incluyen las subcarpetas.
- **Volver a explorar** vuelve a leer las carpetas ahora (la biblioteca
  también lo hace cuando cambia la lista y en cada arranque).
- La línea de estado: cuántos archivos hay, el progreso de la indexación
  y cuántos no se han podido leer. Consulta [la biblioteca](library.md).

## Interfaz {#interface}

![Ajustes, Interfaz: el idioma, la escala de la interfaz, el modo escenario, el tamaño de la letra en el escenario, la nota más corta en una partitura y los compases del pentagrama en vivo](../../images/guide/settings-interface.png)

- **Idioma**: el del sistema, o una de las traducciones. La pantalla
  cambia en el acto.
- **Escala de la interfaz**: texto y controles más grandes o más
  pequeños, de 0,5 a 3. Todo crece ya con una ventana grande o a pantalla
  completa; esto lo hace más grande o más pequeño a partir de ahí.
- **Modo escenario (pantalla completa)**: la vista de escenario (consulta
  [repertorios y modo escenario](setlists.md)); también F11.
- **Tamaño de la letra en el escenario**: lo grande que se muestra la
  letra de una canción en la vista de escenario, de 1 a 4 veces su tamaño
  en la pantalla principal (2 por defecto; consulta
  [Canciones MIDI](songs.md#lyrics)).
- **Nota más corta en una partitura**: corcheas, semicorcheas (la de por
  defecto) o fusas, cada una con sus tresillos (tresillos de corcheas
  para las dos primeras, tresillos de semicorcheas para las fusas). Las
  notas se redondean a ellas en
  [la partitura y el pentagrama en vivo](songs.md#the-score).
- **Compases del pentagrama en vivo**: cuántos compases muestra el
  pentagrama en vivo, de 1 a 16 (4 por defecto).
