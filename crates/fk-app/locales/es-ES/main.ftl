# Fauste Keys — textos de la interfaz.

app-name = Fauste Keys

## Avisos: archivos que no se han cargado.

notice-too-large = { $file }: supera el límite de { $limit } MiB
notice-not-sound-file = { $file }: no es un archivo de sonido (SF2, SF3 o SFZ)
notice-unreadable = { $file }: no se puede leer ({ $detail })
notice-invalid = { $file }: no es un archivo válido ({ $detail })
notice-over-memory = { $file }: se ha alcanzado el límite de memoria de muestras de { $limit } MiB; faltan algunos sonidos
notice-not-found = { $file }: no existe
notice-plugin-failed = { $file }: el plugin no se ha iniciado ({ $detail }); la parte suena con su sonido del sampler
notice-plugin-stopped = { $file }: el plugin se ha detenido o iba demasiado lento; la parte suena con su sonido del sampler
notice-plugin-window = { $file }: la ventana del plugin no se ha abierto ({ $detail })
notice-recording-failed = { $file }: la grabación ha fallado ({ $detail }); se conserva lo grabado
notice-permission-denied = { $file }: no hay permiso para leerlo
notice-damaged = { $file }: estaba dañado; se ha guardado una copia y se usan los valores por defecto

## Recuperación de la interfaz.

ui-crashed = La interfaz ha tenido un error. El audio no se ha visto afectado.
ui-restart = Reiniciar interfaz

## Acerca de.

about-open = Acerca de Fauste Keys
about-version = Versión { $version }
about-copyright = Copyright © 2026 Marc Sánchez Fauste.
about-license = Licenciado bajo la Licencia Pública General de GNU, versión 3 o posterior.
about-license-link = Leer la licencia en línea
about-disclaimer = Desarrollado con ayuda de IA y ofrecido tal cual, sin ninguna garantía. Lo usas bajo tu propia responsabilidad; el autor no acepta responsabilidad alguna por ningún daño.
about-bundled = Este programa incluye los siguientes componentes bajo sus propias licencias:
about-inter = Fuente Inter — SIL Open Font License 1.1
about-phosphor = Phosphor Icons — Licencia MIT
about-crates = También está construido con bibliotecas Rust de código abierto, cada una bajo su propia licencia.
about-close = Cerrar

## Cabecera, secciones y transporte.

header-style = Estilo: { $name }
header-style-none = Estilo: ninguno
header-tempo-down = Bajar tempo
header-tempo-up = Subir tempo
header-tap = Tap
header-tap-tempo = Marcar tempo
header-rec = GRAB
header-recording = Grabando { $time } (pulsa para parar)
header-bar = Compás { $bar } · { $beat }
header-bar-stopped = Compás –
header-chord = ACORDE
header-transpose = TRANSPOSICIÓN
header-transpose-down = Transponer abajo
header-transpose-up = Transponer arriba
header-midi = MIDI
header-audio = Audio
section-group-intro = INTRO
section-group-main = PRINCIPAL
section-group-ending = FINAL
section-group-preset = PRESET
section-intro = Intro { $n }
section-main = Principal { $v }
section-ending = Final { $n }
section-fill = Relleno
section-break = Pausa
section-playing = { $name }, sonando
section-next = { $name }, a continuación
transport-acmp = ACMP
transport-accompaniment = Acompañamiento
transport-sync-start = Inicio sincronizado
transport-sync-stop = Parada sincronizada
transport-start-stop = Inicio/Parada

## Partes, volúmenes y teclado en pantalla.

part-right1 = Derecha 1
part-right2 = Derecha 2
part-right3 = Derecha 3
part-left = Izquierda
part-sound = Sonido de { $part }: { $name }
part-plugin-starting = { $name } (iniciándose)
part-no-sound = ninguno
part-on = SÍ
part-off = NO
style-parts = PARTES DEL ESTILO
acc-rhythm1 = Ritmo 1
acc-rhythm2 = Ritmo 2
acc-bass = Bajo
acc-chord1 = Acordes 1
acc-chord2 = Acordes 2
acc-pad = Pad
acc-phrase1 = Frase 1
acc-phrase2 = Frase 2
acc-rhythm1-short = Rt1
acc-rhythm2-short = Rt2
acc-bass-short = Bajo
acc-chord1-short = Ac1
acc-chord2-short = Ac2
acc-pad-short = Pad
acc-phrase1-short = Fr1
acc-phrase2-short = Fr2
acc-muted = { $name }, silenciado
volume = VOLUMEN
volume-keyboard = Teclado
volume-style = Estilo
volume-master = General
volume-of = Volumen de { $name }
keyboard-name = Teclado en pantalla
keyboard-computer = Teclado del ordenador
keyboard-computer-help = Toca con las letras: A S D F G H J K L ; ' son las teclas blancas, W E T Y U O P las negras; Z y X cambian de octava
keyboard-computer-octave = Octava { $octave }
keyboard-split = Punto de división

## Barra de estado y selector de sonidos.

status-line = Voces { $voices }/{ $max } · CPU { $cpu }% · Latencia { $latency } ms · Cortes { $xruns }
status-substituted = { $n ->
    [one] 1 sonido sustituido
   *[other] { $n } sonidos sustituidos
}
status-substitutions-title = Sonidos sustituidos
status-substitution = Banco { $bank } · Programa { $program }: { $level }
status-notices = Avisos
status-recording-lost = Grabación: se ha perdido algo de audio (el disco va demasiado lento)
status-panic = Pánico
fallback-exact = exacto
fallback-same-msb = mismo grupo de bancos
fallback-general-midi = sonido General MIDI
fallback-first-sound = primer sonido de una biblioteca
fallback-nothing = en silencio: sin sonido
picker-title = Sonido para { $part }
picker-add-sources = Añadir bibliotecas de sonidos…
picker-search = Buscar sonidos
picker-plugins = Plugins
picker-no-sources = Todavía no hay ninguna biblioteca de sonidos cargada.
picker-no-match = Ningún sonido coincide con la búsqueda.
family-piano = Piano
family-chromatic = Percusión cromática
family-organ = Órgano
family-guitar = Guitarra
family-bass = Bajo
family-strings = Cuerda
family-ensemble = Conjunto
family-brass = Metales
family-reed = Lengüeta
family-pipe = Viento
family-synth-lead = Sintetizador solista
family-synth-pad = Sintetizador pad
family-synth-effects = Efectos de sintetizador
family-ethnic = Étnicos
family-percussive = Percusivos
family-sound-effects = Efectos de sonido
family-drums = Baterías

## Diálogos de archivos.

dialog-style-filter = Estilos
dialog-sound-filter = Bibliotecas de sonidos

## Settings
settings-open = Ajustes
settings-back = Volver
settings-audio = Audio
settings-midi = MIDI
settings-arranger = Acompañamiento
settings-sound = Sonido
settings-library = Biblioteca
settings-interface = Interfaz
settings-next-start = Se aplica en el próximo arranque
settings-language = Idioma
settings-language-system = El del sistema
settings-scale = Escala de la interfaz
settings-default = Por defecto
settings-refresh = Actualizar
settings-audio-host = Sistema de audio
settings-audio-device = Dispositivo de audio
settings-sample-rate = Frecuencia de muestreo
settings-buffer = Tamaño del búfer
settings-frames = { $n } muestras
settings-apply-audio = Aplicar y reiniciar el audio
settings-audio-status = Estado
settings-audio-playing = Sonando
settings-audio-lost = Sin sonido
settings-latency = Latencia de salida
settings-realtime = Prioridad de tiempo real
settings-realtime-granted = Concedida
settings-realtime-refused = Denegada
settings-unknown = Desconocido
settings-xruns = Cortes (xruns)
settings-inputs = Puertos de entrada
settings-all-ports = Todos los puertos
settings-port-absent = (no conectado)
settings-midi-out-port = Puerto de salida MIDI
settings-midi-out-none = Ninguno
settings-midi-out-keyboard = Teclado a la salida
settings-midi-out-accompaniment = Acompañamiento a la salida
settings-midi-out-song = Canción a la salida
settings-midi-out-off = No se envía
settings-midi-out-out = Se envía y se oye aquí
settings-midi-out-only = Solo a la salida
settings-local-echo-caption = Entrada del teclado
settings-local-echo = Eco local
settings-touch = Respuesta a la pulsación
settings-touch-curve = Curva de pulsación
touch-soft = Suave
touch-normal = Normal
touch-hard = Dura
touch-fixed = Fija
touch-custom = Personalizada
touch-fixed-velocity = Velocidad fija
settings-controls = Controles
settings-switch-threshold = Umbral de conmutación
settings-switch-hysteresis = Histéresis de conmutación
settings-switch-debounce = Antirrebote (ms)
settings-learn-control = Aprender un control para { $action }
settings-remove-control = Quitar el control de { $action }
settings-learn-key = Aprender una tecla para { $action }
settings-remove-key = Quitar la tecla de { $action }
settings-reset-action = Restablecer { $action }
settings-learning-key = Pulsa una tecla para { $action }… (Escape cancela)
settings-restore-controls = Restablecer todo
settings-move-question = { $what } lo usa { $other }. ¿Moverlo a { $action }?
settings-move = Mover
settings-keep = Mantener
settings-learning = Pulsa un pedal, tecla o control para { $action }…
settings-cancel = Cancelar
source-any-channel = cualquier canal
source-channel = canal { $n }
source-cc = CC { $n }, { $channel }
source-note = Nota { $note }, { $channel }
source-program = Programa { $n }, { $channel }
action-start-stop = Inicio / parada
action-sync-start = Inicio sincronizado
action-sync-stop = Parada sincronizada
action-variation = Main { $v }
action-next-variation = Siguiente variación
action-fill = Relleno
action-break = Break
action-intro = Intro { $n }
action-ending = Final { $n }
action-tap-tempo = Marcar el tempo
action-tempo-up = Subir el tempo
action-tempo-down = Bajar el tempo
action-transpose-up = Subir la transposición
action-transpose-down = Bajar la transposición
action-accompaniment = Acompañamiento sí / no
action-mute = Silenciar { $part }
action-panic = Pánico
action-open-library = Abrir la biblioteca
action-registration = Registro { $n }
action-next-bank = Siguiente banco de registros
action-previous-bank = Banco de registros anterior
action-store-mode = Modo guardar
action-setlist-next = Siguiente canción del repertorio
action-setlist-previous = Canción anterior del repertorio
action-setlist-select = Canción { $n } del repertorio
action-song-play-pause = Canción: reproducir / pausa
action-song-stop = Canción: parar
action-song-bar-back = Canción: compás anterior
action-song-bar-forward = Canción: compás siguiente
action-rotary-speed = Altavoz rotatorio: lento/rápido
action-style-preset = Preset de estilo { $n }
action-song-tempo-up = Subir el tempo de la canción
action-song-tempo-down = Bajar el tempo de la canción
action-open-songs = Abrir las canciones
action-stage-mode = Modo escenario
settings-chord-mode = Modo de acordes
chord-mode-single = Un dedo
chord-mode-fingered = Digitado
chord-mode-full = Teclado completo
settings-chord-window = Ventana de acordes (ms)
transport-harmony = Armonía
action-harmony = Armonía sí/no
settings-harmony-type = Tipo de armonía
settings-harmony-volume = Volumen de la armonía (%)
settings-echo-repeats = Repeticiones del eco
settings-echo-value = Separación del eco
harmony-duet = Dúo
harmony-trio = Trío
harmony-block = Bloque
harmony-octave = Octava
harmony-echo = Eco
echo-quarter = Negra
echo-eighth = Corchea
echo-triplet-eighth = Tresillo de corcheas
echo-sixteenth = Semicorchea
section-group-pad = PAD
action-pad = Pad { $n }
action-pads-stop = Parar pads
action-record = Grabar sí/no
settings-pad = Pad { $n }
settings-pad-none = (sin fichero)
settings-pad-choose = Elegir un fichero para el pad { $n }
settings-pad-choose-short = Elegir…
settings-pad-clear = Quitar el pad { $n }
settings-pad-clear-short = Quitar
settings-pad-loop = Repetir
settings-pad-follow = Seguir el acorde
settings-split = Punto de división
settings-late-fill = Punto de relleno tardío (fracción del compás)
settings-tap-taps = Pulsaciones para marcar el tempo
settings-sync-stop = Parada sincronizada
settings-fill-on-change = Relleno al cambiar de variación
settings-tempo-hold = Mantener el tempo al cargar un estilo
settings-left-hold = Mantener el acorde al soltar la mano izquierda
settings-bass-inversion = Inversión del bajo
settings-tap-starts = Marcar el tempo con el estilo parado lo inicia
settings-stop-with-ending = Parar toca el final
settings-sources = Bibliotecas de sonidos
settings-plugins = Instrumentos plugin (CLAP)
settings-plugins-add-folder = Añadir carpeta de plugins…
settings-plugins-remove-folder = Quitar la carpeta de plugins { $folder }
settings-plugins-rescan = Volver a buscar plugins
settings-plugins-scanning = Buscando plugins…
settings-plugins-none = Todavía no se ha encontrado ningún instrumento plugin.
settings-plugins-found = { $count ->
    [one] Se ha encontrado un instrumento plugin.
   *[other] Se han encontrado { $count } instrumentos plugin.
}
settings-sounds-guide = Dónde encontrar sonidos
settings-source-detail = { $sounds } sonidos · { $memory } · { $warnings } avisos
settings-remove-source = Quitar { $name }
settings-loading = Cargando { $file }…
settings-memory = Memoria de muestras: { $used } de { $limit }
settings-substitutions = Sonidos del estilo sustituidos
settings-no-substitutions = Se encuentran todos los sonidos del estilo.
settings-choose-sound = Elegir sonido…
settings-choose-sound-for = Elegir un sonido para el banco { $bank }, programa { $program }
picker-title-map = Sonido para el banco { $bank }, programa { $program }
settings-max-voices = Voces máximas
settings-reverb = Reverberación
settings-chorus = Chorus
reverb-room = Sala
reverb-hall = Auditorio
reverb-stage = Escenario
reverb-plate = Placa
chorus-chorus = Chorus
chorus-flanger = Flanger
picker-sources-in-settings = Las bibliotecas de sonidos están en Ajustes, en Sonido.

## Style library
library-title = Biblioteca
library-search = Buscar estilos
library-all = Todos
library-favourites = Favoritos
library-all-folders = Todas las carpetas
library-col-name = Nombre
library-col-folder = Carpeta
library-col-tempo = Tempo
library-col-meter = Compás
library-col-song = Canción
library-count = { $count ->
    [one] 1 archivo
   *[other] { $count } archivos
}
library-indexing = Indexando { $done }/{ $total }
library-failed = { $count ->
    [one] 1 no se pudo leer
   *[other] { $count } no se pudieron leer
}
library-no-folders = Aún no hay carpetas en la biblioteca. Añade las carpetas donde guardas tus estilos y canciones MIDI.
library-add-folder = Añadir una carpeta…
library-no-match = Nada coincide
library-open-file = Abrir archivo…
library-toggle-favourite = Favorito { $name }
library-rescan = Volver a explorar
library-search-songs = Buscar canciones
library-search-all = Buscar estilos y canciones
library-kind-styles = Estilos
library-kind-songs = Canciones
library-kind-all = Estilos y canciones
library-bars = { $bars } compases
library-lyrics = letra
library-remove-folder = Quitar { $folder }

## Registrations
registration-group = REGISTROS
registration-bank = Banco: { $name }
registration-add-bank = Añadir un banco
registration-slot = Registro { $n }: { $name }
registration-slot-empty = Registro { $n } (vacío)
registration-default-name = Registro { $n }
registration-store-mode = Guardar
registration-freeze = Congelar
freeze-style = Estilo, tempo y variación
freeze-sounds = Sonidos del teclado
freeze-split = División y modo de acordes
freeze-transpose = Transposición
freeze-effects = Efectos
registration-name = Nombre del registro
registration-store = Guardar
registration-cancel = Cancelar
settings-slots-per-bank = Registros por banco

## Setlists and stage mode
setlist-group = REPERTORIO
setlist-none = Sin repertorio
setlist-open = Repertorios…
setlists-title = Repertorios
setlist-new = Nuevo repertorio
setlist-name = Nombre del repertorio
setlist-add-current = Añadir el registro actual
setlist-entry = { $n }. { $bank } · { $slot }: { $name }
setlist-entry-missing = { $n }. { $bank } · { $slot } (no encontrado)
setlist-note = Nota de la entrada { $n }
setlist-note-hint = Nota
setlist-text-open = Editar el texto de la entrada { $n }
setlist-text = Texto de la entrada { $n }
setlist-text-hint = Letra, acordes o avisos, que se ven en el modo escenario
setlist-move-up = Subir la entrada { $n }
setlist-move-down = Bajar la entrada { $n }
setlist-remove = Quitar la entrada { $n }
stage-next = Siguiente: { $song }
stage-leave = Salir del modo escenario
stage-no-song = Ninguna canción elegida
settings-stage-mode = Modo escenario (pantalla completa)

## Song player (Phase 3)
header-song = Canción: { $name }
header-song-none = Canción…
song-group = CANCIÓN
song-play = Reproducir
song-pause = Pausa
song-stop = Parar
song-bar-back = Compás anterior
song-bar-forward = Compás siguiente
song-position = Compás { $bar } / { $bars }
song-seek = Posición de la canción
song-tempo = Tempo { $ratio } %
song-tempo-down = Bajar el tempo de la canción
song-tempo-up = Subir el tempo de la canción
song-mute = Silenciar canal { $ch }
song-solo = Solo canal { $ch }
song-style = Volver al estilo
dialog-song-filter = Canciones MIDI
settings-lyrics-scale = Tamaño de la letra en el escenario
lyrics-panel = Letra
setlist-entry-song = { $n }. Canción: { $name }
setlist-add-song = Añadir la canción actual

## Insert effects of the keyboard parts
fx-button = FX
fx-of = Efecto de { $part }: { $kind }
plugin-window-button = Ver
plugin-window-of = { $part }: ventana del plugin
fx-title = Efecto de { $part }
fx-kind-none = ninguno
fx-kind-rotary = Altavoz rotatorio
fx-kind-amp = Amplificador
fx-kind-delay = Eco
fx-kind-distortion = Distorsión
fx-kind-phaser = Phaser
fx-mix = Mezcla
fx-rotary-drive = Saturación
fx-rotary-balance = Bocina/tambor
fx-rotary-depth = Profundidad
fx-amp-drive = Ganancia
fx-amp-bass = Graves
fx-amp-treble = Agudos
fx-amp-level = Salida
fx-delay-time = Tiempo de eco
fx-delay-feedback = Realimentación
fx-delay-ping-pong = Ping-pong
fx-delay-tone = Tono
fx-distortion-drive = Saturación
fx-distortion-tone = Tono
fx-distortion-level = Nivel
fx-distortion-hard = Recorte duro
fx-phaser-rate = Velocidad
fx-phaser-depth = Profundidad
fx-phaser-feedback = Realimentación
fx-phaser-stages = 8 etapas
fx-rotary-speed = Velocidad
fx-rotary-slow = Lento
fx-rotary-fast = Rápido
