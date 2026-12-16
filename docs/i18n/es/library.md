# La biblioteca

La biblioteca encuentra un estilo o una canción MIDI entre miles sin abrir
diálogos de archivos. Indexa todos los archivos de estilo y las canciones
MIDI (`.mid`, `.midi`, `.kar`) de las carpetas que le indicas, y busca en
sus nombres, sus carpetas, el título de una canción y los títulos de las
canciones a las que se adapta cada estilo.

## Añadir carpetas {#adding-folders}

Abre la biblioteca con el botón **Estilo** o la tecla **L** (se abre en
los estilos), o con el botón **Canción** o la tecla **M** (se abre en las
canciones). La primera vez ofrece **Añadir una carpeta…**. Se pueden
añadir y quitar más carpetas en **Ajustes › Biblioteca**, que también
tiene **Volver a explorar** y el estado de la indexación. Se incluyen las
subcarpetas. El primer índice de una colección grande tarda unos
segundos; después solo se vuelven a leer los archivos nuevos o
cambiados. Una carpeta de un disco que no está conectado conserva sus
estilos en la biblioteca hasta que se quita de la lista.

El índice (`library.sqlite`) es solo una caché: borrarlo no pierde nada,
se vuelve a construir.

## Buscar {#searching}

![El explorador de la biblioteca: el campo de búsqueda, Estilos, Canciones o los dos, Todos o Favoritos, el filtro de carpeta, y los estilos y canciones encontrados con su carpeta, tempo y compás](../../images/guide/library.png)

Escribe en el campo de búsqueda: cada palabra debe aparecer en el nombre
o la carpeta del estilo, o en una de sus canciones. No importan las
mayúsculas ni los acentos, así que «cafe» encuentra «Café». Primero
aparecen los estilos cuyo nombre empieza por la primera palabra, luego
los demás nombres que contienen todas las palabras, luego los estilos
encontrados por su carpeta y luego los encontrados por una canción: la
columna **Canción** muestra entonces el título y el género de la
canción.

- **Estilos / Canciones / Estilos y canciones** elige qué tipo de archivo
  se lista. Una fila de canción muestra un icono de nota, su título
  (cuando el archivo lo indica), su duración en compases y *letra*
  cuando la tiene.
- **Todos / Favoritos** muestra todos los archivos o solo tus favoritos.
  Un favorito cuyo archivo ya no está (o cuya carpeta se ha quitado)
  sigue en la lista, en gris.
- La lista de **carpetas** limita la búsqueda a una carpeta de la
  colección.
- La línea de estado muestra cuántos archivos hay, el progreso de la
  indexación y cuántos archivos no se han podido leer (en gris; pasa el
  ratón por encima para ver por qué).
- **Abrir archivo…** abre el diálogo de archivos, para un estilo (o, en
  las canciones, una canción MIDI) que esté fuera de la biblioteca.

## Teclas {#keys}

| Tecla | Qué hace |
|---|---|
| ↑ / ↓ | Mover la selección (y salir del campo de búsqueda) |
| Intro | Cargar el estilo o la canción seleccionados; un estilo encontrado por una canción se carga al tempo de la canción; una canción MIDI se carga parada y delante |
| Espacio | Escuchar el estilo seleccionado, o detener la escucha (fuera del campo de búsqueda); las canciones no se escuchan así |
| Ctrl+D (Cmd+D en macOS) | Marcar o desmarcar como favorito el estilo o la canción seleccionados |
| Escape | Cerrar la biblioteca (y detener la escucha) |

Un doble clic también carga un estilo, y la estrella delante de una fila
lo marca como favorito. Mientras la biblioteca está abierta, los demás
atajos del teclado del ordenador esperan.

## Escuchar {#preview}

La escucha toca el estilo seleccionado sobre un acorde de do mayor
mantenido, para que lo oigas sin tocar el teclado. Una marca de
reproducción indica cuál suena. Al detener la escucha, o al cerrar la
biblioteca, vuelve el estilo que estaba cargado antes, con su tempo y su
variación Principal; cargar un estilo conserva el nuevo. No se inicia
una escucha mientras ya suena un estilo.

Los favoritos se guardan en `favourites.json`.
