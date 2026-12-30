# El editor de estilos

La tecla del lápiz, arriba del ala de interpretación, abre el **editor de estilos**,
donde haces un estilo propio: grabas sus partes desde el teclado, copias
partes y secciones de otros estilos, fijas el sonido de cada parte y lo
guardas como archivo de estilo. Pulsa otra vez el lápiz para volver a la
pantalla principal con el editor todavía abierto; **Cerrar el editor** lo
termina y vuelve a cargar el estilo que tenías antes.

Mientras el editor está abierto, el estilo es suyo: los estilos y las
escuchas de la biblioteca esperan hasta que lo cierras, y no se abre
ninguna canción MIDI mientras grabas.

## Empezar {#starting}

- **Estilo nuevo** empieza uno vacío a 120 BPM en 4/4 con Intro A,
  Principal A y Principal B, sus rellenos y Final A. Sus partes de ritmo
  tocan baterías; el bajo, los acordes, el pad y las frases tocan sonidos
  General MIDI que puedes cambiar.
- **Editar una copia de …** empieza a partir del estilo cargado en la
  pantalla principal.

Guardar nunca cambia el archivo del que se abrió un estilo. Un estilo
nuevo o una copia no tiene archivo hasta que eliges uno con **Guardar
como…**; después, **Guardar** escribe en ese archivo. El nombre muestra
*(sin guardar)* mientras hay cambios por guardar.

## La pantalla {#the-screen}

Las secciones están arriba. Debajo, el lado izquierdo tiene las opciones
de grabación, las **partes** de la sección elegida, el estilo del que
copiar y el **sonido** de la parte elegida; el lado derecho tiene las
**notas** de esa parte y sus reglas de transposición, y ocupa el resto de
la ventana. En una ventana estrecha van uno debajo del otro.

## Secciones {#sections}

Los botones de sección eligen la sección en la que trabajas. Su campo de
**compases** fija su longitud (una sección más corta pierde lo que quedaba
más allá de su nuevo final, y una nota mantenida a través del final se
detiene ahí); **Borrar** la quita (un estilo conserva al menos una);
**Añadir sección** añade una de las secciones que faltan, de dos compases.

## Grabar una parte {#recording-a-part}

Cada sección tiene ocho partes: Ritmo 1 y 2, Bajo, Acordes 1 y 2, Pad,
Frase 1 y 2. Elige **Reemplazar** (lo que grabas ocupa el lugar de las
notas de la parte) o **Añadir** (se suma a ellas), y luego pulsa el botón
rojo **Grabar** en la fila de una parte:

1. El estilo se detiene y la sección empieza a repetirse sola, tras
   **Compases de entrada** de clics (uno por defecto, de 0 a 4).
2. Un clic marca cada tiempo mientras se repite. Toca la parte en el
   teclado: oyes el sonido propio de la parte, y las demás partes de la
   sección tocan contigo, en el acorde de origen de la parte.
3. Pulsa **Detener la grabación**. Las notas entran en la parte, ajustadas
   a la rejilla de **Cuantizar** (semicorcheas por defecto; *No* las deja
   como se tocaron). Una nota mantenida más allá del final de la
   repetición termina con la sección, una tocada un poco antes del primer
   tiempo empieza en él, y una tecla todavía pulsada al parar termina
   ahí.

Mientras graba, todo el teclado toca la parte (sin división ni
reconocimiento de acordes), así que las partes de batería usan todas las
teclas. Las notas de la parte siguen a la vista, pero no se pueden editar
hasta que paras.

**Acorde de origen.** El acompañamiento transpone cada parte del acorde
en que se grabó al acorde que tocas. El acorde de origen de una parte es
do mayor séptima salvo que lo cambies con el botón de acorde de su fila:
graba en el acorde que pongas ahí.

**Vaciar** deja vacía una parte de la sección.

## Editar notas {#editing-notes}

![El editor de estilos: las secciones de My Ballad, las partes de Principal A con sus cuentas de notas, los botones de grabar y vaciar, y la rejilla de notas de la parte de batería](../../images/guide/style-editor.png)

Elige una parte por su nombre en la lista de partes: sus notas en la
sección elegida se muestran en una **rejilla** junto a la lista, con las
teclas de abajo arriba y el tiempo de izquierda a derecha (en Ritmo 1 y 2
cada fila es un instrumento de batería, con su nombre General MIDI).

- Haz clic en un lugar vacío para añadir una nota de un paso de
  **Cuantizar** (una semicorchea cuando la cuantización está desactivada).
- Haz clic en una nota para seleccionarla; Mayús+clic añade notas a la
  selección o las quita de ella.
- Arrastra una nota para mover la selección en el tiempo (en pasos de la
  rejilla) y en altura; arrastra los últimos puntos de una nota para
  alargar o acortar la selección. Las notas se quedan dentro de la
  sección.
- **Supr** (o Retroceso) borra la selección; **Velocidad de las notas
  seleccionadas**, encima de la rejilla, fija con qué fuerza suenan.
- Con el zoom a 1, la sección entera cabe a lo ancho de la rejilla (una
  muy larga se desplaza). **Zoom** ensancha la rejilla; **Teclas más graves** y **Teclas más
  agudas** la mueven una octava.

**Tocar Principal A** (o la sección elegida) toca la sección sola, en
bucle, mientras tocas acordes con la mano izquierda como siempre. Cada
cambio que haces se oye en el acto, desde donde haya llegado el bucle.
**Dejar de tocar** lo termina.

## Reglas de transposición {#transposition-rules}

**Reglas de transposición de …**, bajo la rejilla, abre las reglas de la
parte elegida: cómo siguen sus notas los acordes que tocas. Las notas de
la parte se reparten en tres registros mediante **Registro central
desde** y **hasta**; para cada uno:

- **regla de la raíz**: *Transposición de la raíz* mueve cada nota la
  distancia que hay de la raíz del acorde de origen a la del acorde
  tocado, conservando la disposición; *Raíz fija* mantiene cada nota lo
  más cerca posible de donde se escribió; *Guitarra* convierte las notas
  en posiciones de acorde de guitarra.
- **tabla de notas**: *Sin transponer* (batería, efectos), *Melodía*
  (los grados de la escala siguen la escala del acorde), *Acorde* (las
  notas del acorde pasan a ser las del acorde tocado), y las tablas
  menores (melódica, armónica, natural, dórica; cada una también con la
  quinta siguiendo al acorde). Con la regla de guitarra, las tablas son
  general, rasgueo y arpegio.
- **nota del bajo**: la raíz de origen toca la nota del bajo del acorde
  cuando tocas un acorde sobre un bajo (C/E).
- **tecla alta**: con la transposición de la raíz, las raíces por encima
  de ella bajan en lugar de subir.
- **nota más grave** y **nota más aguda**: las notas que quedan fuera se
  pliegan hacia dentro por octavas.
- **al cambiar de acorde**: qué hace una nota que sigue sonando: parar,
  deslizarse a su nueva altura (o a la nueva raíz), o volver a tocarse
  allí. *Generador de notas* viene de estilos hechos en otros programas y
  aquí vuelve a tocarse.

La sección suena con las nuevas reglas en el acto.

## Deshacer y rehacer {#undo-and-redo}

**Deshacer** y **Rehacer** (Ctrl+Z, y Ctrl+Mayús+Z o Ctrl+Y; Cmd en
macOS) recorren hacia atrás y hacia delante todos los cambios desde que
se abrió el editor: notas, reglas, sonidos, secciones, copias y
grabaciones enteras. Se guardan hasta 200 cambios (`editor.undo_steps`);
un cambio nuevo después de deshacer descarta lo que se podía rehacer.

## Copiar de otro estilo {#copying-from-another-style}

**Abrir un estilo del que copiar…** carga un segundo estilo. Elige una de
sus secciones y luego:

- **Copiar** en la fila de una parte pone esa parte (sus notas y
  sus reglas de acordes) en lugar de la parte de la sección en la que
  trabajas;
- **Copiar … a este estilo** copia la sección entera, con el mismo
  nombre, reemplazándola si el estilo la tiene.

Un estilo con otra resolución conserva su ritmo: sus notas se escalan a
las del estilo editado.

## Sonidos {#sounds}

El panel bajo las partes tiene el sonido de la parte elegida en el
estilo: programa, banco MSB y LSB, volumen, panorama, y los envíos a reverberación y chorus
(0–127). Las baterías son el banco MSB 127 (u otro de los bancos de
batería fijados en `sound.drum_bank_msbs`).

## Dónde están los ajustes {#where-the-settings-live}

La rejilla de cuantización, la entrada y los cambios que se guardan para
deshacer son `editor.quantise`, `editor.count_in_bars` y
`editor.undo_steps` en `config.json`.
