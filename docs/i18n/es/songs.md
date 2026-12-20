# Canciones MIDI

Fauste Keys toca archivos MIDI estándar (`.mid`, `.midi`, `.kar`) con tus
propias bibliotecas de sonidos, para que puedas tocar con una canción:
las partes del teclado (Derecha 1, Derecha 2, Izquierda) siguen sonando
encima, igual que sobre un estilo.

## Abrir una canción {#opening-a-song}

Pulsa **Canción…** arriba a la izquierda (o **M**): la [biblioteca](library.md)
se abre en las canciones; elige una y pulsa Intro, o usa **Abrir
archivo…** para una canción fuera de las carpetas de la biblioteca. La
canción se carga parada, al principio: no suena nada hasta que la
inicias. Un archivo que no se puede leer (no es un archivo MIDI, es un
archivo de formato 2, supera `limits.max_smf_bytes`) muestra un mensaje,
y se queda la canción que tenías.

Cada programa que usa la canción se busca en el
[mapa de sonidos](settings.md), como los de un estilo; las peticiones que
el mapa no ha podido atender con exactitud aparecen en la lista de
sonidos sustituidos. Añadir o quitar una biblioteca de sonidos actualiza
los sonidos de la canción en el acto.

## El panel de la canción {#the-song-panel}

![Una canción MIDI delante: las teclas de la canción en el ala del estilo con su transporte, compás, tempo, Partitura y Volver al estilo, la letra en la pantalla, y un fader por canal en la mesa de faders con sus teclas de silencio y solo y un Restablecer](../../images/guide/song.png)

Mientras la canción está **delante** (más abajo), sus teclas ocupan el
lugar de las teclas de sección en el ala del estilo, sus canales ocupan
el de las partes del estilo en la mesa de faders, y la pantalla muestra
su nombre, compás, tiempo, tempo y letra:

- **■** para y vuelve al principio; **⏮ / ⏭** van al compás anterior o
  siguiente; **▶ / ⏸** reproducen y ponen en pausa.
- **Compás 3 / 12** es la posición; arrastra el deslizador y suéltalo
  para saltar a un compás. Saltar con la canción parada o en pausa la
  deja en pausa allí.
- **− Tempo 100 % +** escala el tempo propio de la canción (y sus cambios
  de tempo), del 25 % al 400 %.
- Un fader por cada canal que toca notas, con su número y el sonido que
  toca en la pequeña pantalla de debajo (los faders se estrechan cuando
  suenan más de ocho canales; cuando la ventana es demasiado estrecha
  para todos, **◀** y **▶** encima de ellos muestran los demás): **M**
  silencia el canal, **S** lo pone en solo (con algún solo activado, solo
  suenan los canales en solo). Se restablecen al cargar otra canción.
- El **fader** de cada canal muestra su volumen tal como lo fija la
  canción. Muévelo y tu volumen sustituye al de la canción en ese canal;
  cada canción recuerda sus faders, incluso tras un reinicio. Haz doble
  clic en un fader para devolver el canal a la canción; **Restablecer**,
  encima de los canales, los devuelve todos.
- **Volver al estilo** vuelve a poner el estilo delante.

La transposición de la aplicación (**TRANSPOSICIÓN** `−`/`+` en el
bloque de transporte, ← y → por defecto) también mueve la canción, salvo sus canales de batería, para que
te quedes en la tonalidad de la canción.

Al final, la canción se detiene y vuelve a su principio.

## La canción y el estilo {#the-song-and-the-style}

La canción y el estilo nunca suenan a la vez:

- iniciar la canción detiene el estilo en el acto, sin final;
- iniciar el estilo pone la canción en pausa, que conserva su posición.

El último de los dos que has cargado o iniciado está **delante**:
**Inicio/Parada** (el espacio y el pedal tonal por defecto) reproduce y
pone en pausa la canción cuando está delante, y **Subir/Bajar tempo**
cambian su proporción de tempo. Una acción de sección (una variación, un
relleno, una intro, un final) vuelve a poner el estilo delante, salvo que
la canción esté sonando: una pulsación accidental del pedal de variación
durante una canción no le quita Inicio/Parada.

Mientras suena una canción, las teclas nunca inician el estilo (el inicio
sincronizado espera), así que puedes añadir notas en la zona de acordes.

## Canciones en registros y repertorios {#songs-in-registrations-and-setlists}

- Un [registro](registrations.md) guardado con la canción delante guarda
  la canción, su proporción de tempo, sus silencios, sus solos y los
  faders de sus canales.
  Recuperarlo carga la canción parada y delante, con los sonidos del
  registro: una sola pulsación prepara una canción para tocar con ella.
  Si esa canción ya está cargada, sigue sonando, con la proporción, los
  silencios y los solos guardados. Un registro guardado con el estilo
  delante no guarda ninguna canción, y vuelve a poner el estilo delante
  (salvo que esté sonando una canción).
- Una entrada de [repertorio](setlists.md) puede ser una canción:
  **Añadir la canción actual** en el editor de repertorios. Ir a ella
  carga la canción parada y delante, y deja los sonidos del teclado como
  están; para cambiar también los sonidos, usa en su lugar un registro
  que contenga la canción. Una entrada de canción cuyo archivo ya no está
  se salta.

## Teclas y controles {#keys-and-controls}

Cada paso de la canción es una acción que se puede asignar a una tecla,
un pedal o un control (**Ajustes › Controles**): *Canción: reproducir /
pausa*, *Canción: parar* (**Inicio**), *Canción: compás anterior*
(**J**), *Canción: compás siguiente* (**K**), *Subir el tempo de la
canción* y *Bajar el tempo de la canción*, y *Abrir las canciones*
(**M**). El espacio, las teclas de tempo y el pedal de inicio/parada
también actúan sobre la canción mientras está delante.

## Letra {#lyrics}

Cuando la canción trae letra, se muestra en la pantalla: la
línea que se canta, con sus sílabas iluminándose al llegar a ellas, y la
línea siguiente debajo, atenuada. Antes de la primera línea, espera
atenuada. Un hueco antes de una línea marca una estrofa nueva.

- La letra se lee de los eventos de letra del archivo o, cuando no tiene,
  de su pista de texto más cargada (una pista con solo unas pocas
  palabras, como el nombre de un instrumento, no se toma como letra).
- El texto con acentos se lee bien tanto si el archivo se guardó en UTF-8
  como en la antigua codificación de Europa occidental.
- Las líneas que el archivo da antes de que empiece la música (quién la
  secuenció, un aviso) no se muestran como letra: pasa el ratón por el
  nombre de la canción para leerlas, con el artista. Cuando el archivo da
  un título, la pantalla lo muestra en lugar del nombre del archivo.
- Solo tú ves la letra: no hay una segunda ventana para el público.

## La partitura {#the-score}

![La partitura del canal de la melodía de la canción, con el compás que suena resaltado, sobre el teclado en pantalla](../../images/guide/score.png)

**Partitura** en las teclas de la canción muestra un canal de la canción
en notación estándar, entre la mesa de faders y el teclado en pantalla; se sigue
mostrando hasta que la desactivas, también en el siguiente arranque.

- Se abre en la melodía: el canal sobre el que se canta la letra o, en
  una canción sin letra, el canal más agudo de los que tocan en al menos
  una cuarta parte de los compases (nunca la batería). **Canal de la
  partitura** elige otro de los canales que tocan.
- Un canal que nunca baja del la por debajo del do central se escribe en
  un pentagrama de clave de sol, uno que nunca sube del mi por encima del
  do central en clave de fa, y cualquier otro en los dos, divididos en el
  do central. Las claves, las armaduras y los compases vienen de la
  canción; una canción que no indica tonalidad se escribe en la
  tonalidad a la que mejor se ajustan sus notas.
- Las notas se redondean a la semicorchea o al tresillo de corcheas más
  cercano (la nota más corta es un ajuste: consulta
  [Ajustes](settings.md#interface)). Cada pentagrama es una voz: las
  notas que empiezan juntas forman un acorde, y una nota que sigue
  sonando cuando empieza la siguiente se corta ahí. Las notas que se
  mantienen más allá de un tiempo o de una barra de compás se ligan.
- Mientras la canción suena, el compás en el que está se ilumina y la
  partitura lo sigue, pasando a la línea siguiente a mitad del último
  compás de una línea. Parada o en pausa, puedes desplazarte libremente,
  y un clic en un compás lleva la canción allí.
- Una canción cuyo tiempo se mide en fotogramas en lugar de tiempos
  (algo raro) no tiene partitura, y la vista lo indica. Una partitura se
  detiene tras 5000 compases (`score.max_bars` en el archivo de
  configuración), y la vista lo indica.

## El pentagrama en vivo {#the-live-staff}

**Pentagrama en vivo**, junto a **Teclado del ordenador** en la barra
de estado, muestra lo que tocas en notación sobre un sistema de piano
dividido en el do central, con el acorde reconocido encima. Las notas
mantenidas crecen mientras suenan; los últimos cuatro compases (un
ajuste, de 1 a 16) pasan al ritmo del estilo o de la canción mientras
suena alguno, y a un compás cada dos segundos si no. Se escribe en do, y
se sigue mostrando en el siguiente arranque hasta que lo desactivas.

## Modo escenario {#stage-mode}

Con la canción delante, la vista de escenario muestra su transporte y su
posición en botones grandes en lugar de los botones de sección, y la
letra en grande a lo ancho de la pantalla. **Ajustes › Interfaz › Tamaño
de la letra en el escenario** fija su tamaño (de 1 a 4 veces el de la
pantalla principal, 2 por defecto).
