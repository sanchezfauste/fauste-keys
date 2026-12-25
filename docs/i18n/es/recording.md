# Grabar

El botón **GRAB** de arriba a la derecha graba lo que tocas. Púlsalo otra vez para
parar. Mientras graba, está iluminado y muestra el tiempo transcurrido.

Cada grabación crea dos archivos con el mismo nombre, la fecha y la hora
en que empezó (`2026-12-11 21-04-37.wav` y `.mid`):

- **El WAV** es el sonido tal como lo oyes: todo lo que tocas, el estilo,
  la canción y los efectos. Es estéreo en coma flotante de 32 bits a la
  frecuencia de muestreo del dispositivo de audio, así que cualquier
  editor de audio lo abre.
- **El archivo MIDI** contiene cada nota, pedal, controlador y cambio de
  sonido que ha tocado la aplicación, en tres pistas: lo que tocas (las
  partes del teclado y los pads), el acompañamiento y la canción MIDI.
  Cada pista nombra su propio puerto MIDI, para que los canales que
  comparten los grupos queden separados. Su tiempo es exacto al tempo
  fijado cuando empezó la grabación. El sonido que tenía cada canal al
  principio se escribe al comienzo para el acompañamiento, la canción y
  los pads (las partes del teclado tocan sonidos que has elegido de tus
  bibliotecas, que no tienen número de programa que escribir), y una nota
  que sigue pulsada al parar se termina ahí.

Las grabaciones van a una carpeta **Recordings** de la carpeta de datos de
la aplicación (consulta
[dónde guarda la aplicación sus archivos](data-and-backups.md#where-the-app-keeps-its-files)).
Para grabar en otro sitio, fija `recording.folder` en `config.json`.

La grabación nunca empieza sola: después de un arranque o un reinicio
está desactivada. Salir mientras se graba termina los dos archivos. Si un
archivo no se puede crear o escribir (una carpeta que no se puede crear,
un disco lleno), la grabación se detiene, un mensaje dice por qué, y se
conserva lo grabado hasta entonces.

Si el disco no da abasto, se deja fuera un tramo de audio en lugar de
dejar que el sonido tartamudee. La barra de estado indica entonces que se
ha perdido audio. `recording.queue_ms` fija cuánto audio puede esperar al
disco (2 segundos por defecto).

**Grabar sí/no** se puede asignar a un control MIDI o a una tecla del
ordenador en **Ajustes › Controles**.
