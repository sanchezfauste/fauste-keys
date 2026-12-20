# Cantar a través de la aplicación

Conecta un micrófono a la entrada de audio del ordenador (o a una
interfaz de audio USB) y elígelo en **Ajustes › Audio › Micrófono**. La
entrada debe grabar a la frecuencia de muestreo de la aplicación (la del
dispositivo de audio); si no puede, un mensaje lo indica.

El botón **MIC** de arriba a la derecha activa y desactiva tu voz. Está
**desactivado cada vez que arranca la aplicación**, para que un micrófono
olvidado cerca de un altavoz nunca acople por sí solo. Por el mismo
motivo se desactiva cada vez que eliges otro micrófono o se desenchufa el
micrófono, y no hace nada mientras no hay ningún micrófono abierto. La
barrita de su parte inferior muestra el nivel de entrada incluso con la voz
desactivada: canta y comprueba que se mueve antes de activarla.

Tu voz sale en el centro de la mezcla con el teclado y el estilo, pasa
por el ecualizador y el limitador generales, y forma parte de cada
[grabación](recording.md).

## La cadena de voz {#the-voice-chain}

En **Ajustes › Audio**, una vez elegido un micrófono:

- **Canal del micrófono**: el primer canal de la entrada, o los dos
  canales mezclados (para una interfaz con el micrófono en cualquiera de
  los lados).
- **Ganancia de la voz**: de −24 a +24 dB.
- **Corte de graves**: quita el retumbe y el ruido de manipulación por
  debajo de su frecuencia de corte (40–300 Hz).
- **Compresor de voz**: iguala el canto fuerte y el suave: el umbral
  (−60–0 dB), la proporción (1–20) y la ganancia de compensación
  (0–24 dB).
- **Eco de voz**: repite tras el tiempo del eco (20–2000 ms), con
  realimentación (cuánto duran las repeticiones) y nivel.
- **Reverberación de la voz** y **Chorus de la voz**: cuánta voz va a la
  reverberación y al chorus de la aplicación (0–127).

No hay armonía vocal.

**Micrófono sí/no** se puede asignar a un control MIDI o a una tecla del
ordenador en **Ajustes › Controles**, para un interruptor de pie.

## Latencia {#latency}

La aplicación guarda un poco de la entrada en reserva para que una
entrada que llega tarde nunca corte el sonido: aproximadamente la mitad
de `mic.queue_ms` (40 ms por defecto, o sea unos 20 ms), más el retardo
propio del dispositivo de audio. Si la entrada llega tarde, ese instante
queda en silencio. Un `mic.queue_ms` menor en `config.json` reduce el
retardo, a cambio de más huecos.
