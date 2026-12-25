# Solución de problemas

Lo que va mal se dice en **Avisos**, en la barra de estado, y la música
sigue con lo que funciona.

## No hay sonido {#no-sound}

1. En **Ajustes › Audio**, mira el **Estado**. Si no está sonando, elige el
   dispositivo y pulsa **Aplicar y reiniciar el audio**.
2. Si el estado nombra una frecuencia de muestreo, el dispositivo solo
   funciona a esa: elígela en **Frecuencia de muestreo** y reinicia la
   aplicación.
3. Si el dispositivo funciona, mira el volumen de la parte y el principal,
   y si hay una biblioteca de sonidos cargada (**Ajustes › Sonido**).

Cuando se desenchufa un dispositivo, el estilo mantiene su posición en
silencio y la aplicación vuelve a abrir el dispositivo cuando regresa.

## Chasquidos o cortes {#clicks-or-gaps}

**Cortes (xruns)**, en la barra de estado y en **Ajustes › Audio**, cuenta
los cortes de audio.

- Sube el **Tamaño del búfer** y reinicia la aplicación. Las teclas
  responden un poco más tarde.
- Cierra otros programas.
- Si **Prioridad de tiempo real** dice que el sistema no la ha dado, el
  sonido compite con los demás programas. En Linux, tu usuario necesita
  permiso para el tiempo real.
- Baja el número máximo de voces.

## El teclado no hace nada {#the-keyboard-does-nothing}

En **Ajustes › MIDI**, mira que su puerto esté y tenga la casilla marcada.
Uno que no está enchufado dice «(no conectado)» y se abre solo cuando
vuelve. Puede que otro programa lo esté usando: en Windows, muchos
controladores solo dejan que lo abra uno.

Los atajos del teclado del ordenador no hacen nada en algunas ventanas:
consulta [Teclado](keyboard.md).

## Una nota que no para {#a-note-that-does-not-stop}

Escape lo silencia todo.

## Un archivo no se carga {#a-file-does-not-load}

El aviso nombra el archivo y el motivo: no es de un formato conocido, no se
puede leer, o la memoria para las muestras está llena, y entonces faltan
algunos sonidos.

## Un plugin se detiene {#a-plugin-stops}

La parte toca en su lugar su sonido del sampler, y el aviso nombra el
plugin. Los plugins funcionan separados de la aplicación, así que uno que
falla no se lleva la música con él. Si no arranca ninguno, mira que
`fauste-keys-plugin-host` esté junto a la aplicación; todos los paquetes
llevan los dos.

## «La interfaz ha tenido un error» {#the-interface-hit-an-error}

La música sigue sonando. Pulsa **Reiniciar interfaz**.

## Avisar al autor {#telling-the-author}

Abre una [issue](https://github.com/sanchezfauste/fauste-keys/issues) con
lo que hiciste, lo que pasó y los archivos de la carpeta `logs`
([dónde](data-and-backups.md#where-the-app-keeps-its-files)). Pueden
contener rutas de archivos y nombres de dispositivos: míralos antes de
enviarlos. Nunca se envía nada por sí solo.
