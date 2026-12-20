# Encontrar mejores sonidos

Fauste Keys toca las bibliotecas de sonidos que le des. No incluye
ninguna y no descarga nada. Esta página explica qué buscar y dónde se
suelen publicar esas bibliotecas.

## Dos tipos de biblioteca {#two-kinds-of-library}

- **Una SoundFont General MIDI** (`.sf2` o `.sf3`). Es un solo archivo
  con los 128 instrumentos General MIDI y las baterías, numerados igual
  en todas las bibliotecas de este tipo. Los estilos piden sonidos General
  MIDI, así que un archivo así da sonido a **todas las partes del
  estilo**. Empieza por aquí.
  - Los tamaños van de unos pocos MB a cerca de 1 GB. Una más grande
    suele tener más capas de velocidad y muestras más largas, lo que
    importa sobre todo en el piano, la cuerda y los metales.
- **Instrumentos SFZ** (`.sfz` con una carpeta de muestras WAV o FLAC).
  Cada uno es un único instrumento detallado: un piano de cola, un
  órgano, una sección de cuerda, una batería. Pon uno en **Derecha 1** y
  deja la SoundFont para el estilo.
  - Un piano SFZ puede ocupar varios GB. Fauste Keys lee las muestras WAV
    grandes del disco mientras suenan, así que no necesita tanta memoria
    (consulta [Ajustes › Sonido](settings.md#sound)). Las muestras FLAC y
    las SoundFonts se cargan enteras en memoria.

## Qué buscar {#what-to-look-for}

- **Capas de velocidad.** Son grabaciones a varias intensidades. Con más
  capas, tocar suave y fuerte suena como notas distintas y no como la
  misma nota más alta. Los pianos son los que más ganan (8 capas o más
  está bien).
- **Muestras de liberación** (SFZ). Son el sonido del apagador de un
  piano o de una tecla de órgano al soltarse. Fauste Keys las toca cuando
  sueltas una tecla, y después del pedal de resonancia cuando está
  pisado.
- **Round robins.** Son varias tomas de la misma nota, usadas por turnos.
  Así un golpe de batería repetido o una escala rápida no suenan como una
  ametralladora.
- **Todas las teclas muestreadas** en lugar de una muestra estirada sobre
  varias teclas. Las muestras estiradas suenan más pobres cuanto más
  lejos de su altura se tocan.
- **Frecuencia de muestreo y tamaño.** 44,1 o 48 kHz es suficiente. Una
  frecuencia mayor cuesta memoria y disco sin una diferencia que vayas a
  oír a través de la aplicación.
- **Articulaciones** (en SFZ). Cambios por tecla, muestras de legato y
  muestras con el pedal pisado. Fauste Keys toca lo que describe el
  archivo.

## Licencias {#licences}

Lee la licencia antes de confiar en una biblioteca, sobre todo para un
trabajo remunerado.

- **Permisiva (dominio público, o una licencia que solo pide
  reconocimiento).** Úsala para lo que quieras. Cita al autor cuando la
  licencia lo pida.
- **Compartir igual.** Puedes usarla y compartirla. Lo que derives de las
  propias muestras (una biblioteca editada, por ejemplo) debe compartirse
  con las mismas condiciones. Hacer música con ella, en directo o
  grabada, normalmente no plantea problemas.
- **No comercial.** No puedes usarla para trabajos remunerados: una
  actuación pagada, una grabación comercial, un vídeo monetizado. En casa
  no hay problema.
- **«De uso libre» sin texto de licencia.** No está claro qué puedes
  hacer. Pregunta al autor o úsala solo para practicar.

Una biblioteca que incluye muestras de otras fuentes puede tener varias
licencias: lee cada una.

## Dónde se publican las bibliotecas {#where-libraries-are-published}

Fauste Keys no nombra ningún sitio. Estos son los tipos de lugares donde
suelen estar las bibliotecas gratuitas:

- **Las páginas propias de los autores de bibliotecas de muestras.**
  Autores independientes y estudios pequeños suelen regalar un piano, un
  órgano o un juego General MIDI junto a su trabajo de pago.
- **Proyectos de música de código abierto.** Los programas de notación,
  los trackers y los sintetizadores por software suelen incluir una
  SoundFont General MIDI con una licencia libre y la publican para
  descargar.
- **Archivos comunitarios de instrumentos SFZ y SoundFont.** Hay sitios
  que reúnen bibliotecas gratuitas con sus licencias, a menudo ordenadas
  por instrumento.
- **Foros de músicos.** Los hilos que comparan pianos gratuitos o juegos
  General MIDI son una buena forma de oír demostraciones antes de
  descargar gigabytes.
- **Colecciones de muestras de dominio público.** Proyectos académicos y
  de archivo graban instrumentos nota a nota y los publican libremente.

Descarga solo de la página del propio autor o proyecto, o de un archivo
que muestre la licencia. Prefiere la versión SFZ o SF2 cuando una
biblioteca viene en varios formatos.

## Añadir una biblioteca {#adding-a-library}

1. Descomprime la descarga en una carpeta que se quede donde está. Un
   archivo SFZ encuentra sus muestras de forma relativa a sí mismo.
2. Usa **Añadir bibliotecas de sonidos…**, en el selector de sonidos o
   en [Ajustes › Sonido](settings.md#sound), y elige el archivo `.sf2`,
   `.sf3` o `.sfz`.
3. Elígela para una parte del teclado en el selector de sonidos.

Para las partes del estilo:

- Una parte del estilo que pide un sonido General MIDI lo toca de la
  primera biblioteca que lo tiene, **en el orden en que se añadieron**.
  Un instrumento SFZ cuenta como programa 1 (piano), así que **añade
  primero la SoundFont General MIDI**. Si no, un órgano SFZ añadido antes
  tocaría todas las partes del estilo que piden un piano.
- Cuando un estilo pide un sonido que no tiene ninguna biblioteca, suena
  el más parecido. **Ajustes › Sonido › Sonidos del estilo sustituidos**
  lista estas sustituciones, y **Elegir sonido…** fija una para siempre.
  La elección se guarda en el mapa de sonidos.

## Instrumentos plugin {#plugin-instruments}

<a id="clap-instruments"></a>
Una parte del teclado también puede tocar un **instrumento plugin CLAP o
VST3**: un programa sintetizador o sampler en un archivo `.clap` o un
paquete `.vst3`. Los plugins no están integrados en Fauste Keys ni se
distribuyen con él; existen muchos gratuitos y de código abierto, y las
páginas de sus creadores dicen en qué sistemas funcionan.

1. Instala el plugin como indiquen su instalador o su página. Los plugins
   CLAP van en la carpeta CLAP del sistema: `~/.clap` o `/usr/lib/clap`
   en Linux, `C:\Program Files\Common Files\CLAP` en Windows y
   `~/Library/Audio/Plug-Ins/CLAP` en macOS; los plugins VST3, en la
   carpeta VST3 de al lado (`~/.vst3` o `/usr/lib/vst3`,
   `C:\Program Files\Common Files\VST3`,
   `~/Library/Audio/Plug-Ins/VST3`). Un plugin guardado en otro sitio se
   encuentra una vez que su carpeta se añade en
   [Ajustes › Sonido](settings.md#sound).
2. **Volver a buscar plugins** en Ajustes › Sonido.
3. En el selector de sonidos de una parte del teclado, elígelo en
   **Plugins**.

Cada plugin se ejecuta en un proceso propio, así que un plugin que falla
o no da abasto con el audio nunca detiene el sonido: su parte vuelve a su
sonido de biblioteca y un aviso lo indica. Los plugins solo suenan en las
partes del teclado; las partes del estilo y las canciones MIDI siempre
tocan tus bibliotecas de sonidos. Los registros guardan el plugin que
toca una parte y sus ajustes.

Para cambiar el sonido de un plugin, pulsa **Ver** en la tarjeta de su
parte en la pantalla: se abre la ventana del propio plugin (en Linux
funciona a través de X11, que los escritorios Wayland ofrecen). Cambia lo
que quieras y cierra la ventana, con su botón de cierre o con **Ver** otra
vez: la parte conserva el cambio, también tras un reinicio. Salir de
Fauste Keys también lo conserva. Un plugin sin ventana propia, o un
sistema sin pantalla, da un aviso en su lugar.

## Una configuración sugerida {#a-suggested-set-up}

- Una buena **SoundFont General MIDI** para los estilos, añadida primero:
  una de tamaño medio (100–500 MB) es un buen equilibrio.
- Un **piano SFZ** para Derecha 1.
- Opcionalmente, un **órgano o una cuerda SFZ** para Derecha 2 o
  Izquierda, o el **Órgano de drawbars** integrado, que no necesita
  biblioteca. Usa un efecto de inserción (**FX**: el altavoz rotatorio en
  un órgano, por ejemplo) para terminar el sonido.
