# Fauste Keys — interface strings (en-US is the source).

app-name = Fauste Keys

## Notices: files that did not load.

notice-too-large = { $file }: larger than the limit of { $limit } MiB
notice-not-sound-file = { $file }: not a sound file (SF2, SF3 or SFZ)
notice-unreadable = { $file }: cannot be read ({ $detail })
notice-invalid = { $file }: not a valid file ({ $detail })
notice-over-memory = { $file }: the sample memory limit of { $limit } MiB is reached; some sounds are missing
notice-not-found = { $file }: does not exist
notice-plugin-failed = { $file }: the plugin did not start ({ $detail }); the part plays its sampler sound
notice-plugin-stopped = { $file }: the plugin stopped or was too slow; the part plays its sampler sound
notice-plugin-window = { $file }: the plugin's window did not open ({ $detail })
notice-recording-failed = { $file }: the recording failed ({ $detail }); what was recorded is kept
notice-permission-denied = { $file }: no permission to read it
notice-damaged = { $file }: was damaged; a copy was kept and the defaults are used

## Interface recovery.

ui-crashed = The interface hit an error. Audio is not affected.
ui-restart = Restart interface

## About.

about-open = About Fauste Keys
about-version = Version { $version }
about-copyright = Copyright © 2026 Marc Sánchez Fauste.
about-license = Licensed under the GNU General Public License, version 3 or later.
about-license-link = Read the licence online
about-disclaimer = Developed with AI assistance and provided as is, without any warranty. You use it at your own risk; the author accepts no liability for any damage.
about-bundled = This program includes the following components under their own licences:
about-inter = Inter font — SIL Open Font License 1.1
about-phosphor = Phosphor Icons — MIT License
about-crates = It is also built with open-source Rust libraries, each under its own licence.
about-close = Close

## Header, sections and transport.

header-style = Style: { $name }
header-style-none = Style: none
header-tempo-down = Tempo down
header-tempo-up = Tempo up
header-tap = Tap
header-tap-tempo = Tap tempo
header-rec = REC
header-recording = Recording { $time } (press to stop)
header-bar = Bar { $bar } · { $beat }
header-bar-stopped = Bar –
header-chord = CHORD
header-transpose = TRANSPOSE
header-transpose-down = Transpose down
header-transpose-up = Transpose up
header-midi = MIDI
header-audio = Audio
section-group-intro = INTRO
section-group-main = MAIN
section-group-ending = ENDING
section-group-preset = PRESET
section-intro = Intro { $n }
section-main = Main { $v }
section-ending = Ending { $n }
section-fill = Fill
section-break = Break
section-playing = { $name }, playing
section-next = { $name }, next
transport-acmp = ACMP
transport-accompaniment = Accompaniment
transport-sync-start = Sync start
transport-sync-stop = Sync stop
transport-start-stop = Start/Stop

## Parts, volumes and the on-screen keyboard.

part-right1 = Right 1
part-right2 = Right 2
part-right3 = Right 3
part-left = Left
part-sound = { $part } sound: { $name }
part-plugin-starting = { $name } (starting)
part-no-sound = none
part-on = ON
part-off = OFF
style-parts = STYLE PARTS
acc-rhythm1 = Rhythm 1
acc-rhythm2 = Rhythm 2
acc-bass = Bass
acc-chord1 = Chord 1
acc-chord2 = Chord 2
acc-pad = Pad
acc-phrase1 = Phrase 1
acc-phrase2 = Phrase 2
acc-rhythm1-short = Rh1
acc-rhythm2-short = Rh2
acc-bass-short = Bass
acc-chord1-short = Ch1
acc-chord2-short = Ch2
acc-pad-short = Pad
acc-phrase1-short = Ph1
acc-phrase2-short = Ph2
acc-muted = { $name }, muted
volume = VOLUME
volume-keyboard = Keyboard
volume-style = Style
volume-master = Master
volume-of = { $name } volume
keyboard-name = On-screen keyboard
keyboard-computer = Computer keyboard
keyboard-computer-help = Play with the letters: A S D F G H J K L ; ' are the white keys, W E T Y U O P the black ones; Z and X change the octave
keyboard-computer-octave = Octave { $octave }
keyboard-split = Split point

## Status bar and sound picker.

status-line = Voices { $voices }/{ $max } · CPU { $cpu }% · Latency { $latency } ms · Xruns { $xruns }
status-substituted = { $n ->
    [one] 1 sound substituted
   *[other] { $n } sounds substituted
}
status-substitutions-title = Sound substitutions
status-substitution = Bank { $bank } · Program { $program }: { $level }
status-notices = Notices
status-recording-lost = Recording: some audio was lost (the disk is too slow)
status-panic = Panic
fallback-exact = exact
fallback-same-msb = same bank group
fallback-general-midi = General MIDI sound
fallback-first-sound = first sound of a library
fallback-nothing = silent: no sound found
picker-title = Sound for { $part }
picker-add-sources = Add sound libraries…
picker-search = Search sounds
picker-plugins = Plugins
picker-no-sources = No sound library loaded yet.
picker-no-match = No sound matches the search.
family-piano = Piano
family-chromatic = Chromatic percussion
family-organ = Organ
family-guitar = Guitar
family-bass = Bass
family-strings = Strings
family-ensemble = Ensemble
family-brass = Brass
family-reed = Reed
family-pipe = Pipe
family-synth-lead = Synth lead
family-synth-pad = Synth pad
family-synth-effects = Synth effects
family-ethnic = Ethnic
family-percussive = Percussive
family-sound-effects = Sound effects
family-drums = Drum kits

## File dialogs.

dialog-style-filter = Styles
dialog-sound-filter = Sound libraries

## Settings
settings-open = Settings
settings-back = Back
settings-audio = Audio
settings-midi = MIDI
settings-arranger = Arranger
settings-sound = Sound
settings-library = Library
settings-interface = Interface
settings-next-start = Applies at the next start
settings-language = Language
settings-language-system = System
settings-scale = Interface scale
settings-default = Default
settings-refresh = Refresh
settings-audio-host = Audio host
settings-audio-device = Audio device
settings-sample-rate = Sample rate
settings-buffer = Buffer size
settings-frames = { $n } frames
settings-apply-audio = Apply and restart audio
settings-audio-status = Status
settings-audio-playing = Playing
settings-audio-lost = Not playing
settings-latency = Output latency
settings-realtime = Real-time priority
settings-realtime-granted = Granted
settings-realtime-refused = Refused
settings-unknown = Unknown
settings-xruns = Xruns
settings-inputs = Input ports
settings-all-ports = All ports
settings-port-absent = (not connected)
settings-midi-out-port = MIDI output port
settings-midi-out-none = None
settings-midi-out-keyboard = Keyboard to the output
settings-midi-out-accompaniment = Accompaniment to the output
settings-midi-out-song = Song to the output
settings-midi-out-off = Not sent
settings-midi-out-out = Sent and heard here
settings-midi-out-only = Output only
settings-local-echo-caption = Keyboard input
settings-local-echo = Local echo
settings-touch = Touch response
settings-touch-curve = Touch curve
touch-soft = Soft
touch-normal = Normal
touch-hard = Hard
touch-fixed = Fixed
touch-custom = Custom
touch-fixed-velocity = Fixed velocity
settings-controls = Controls
settings-switch-threshold = Switch threshold
settings-switch-hysteresis = Switch hysteresis
settings-switch-debounce = Debounce (ms)
settings-learn-control = Learn a control for { $action }
settings-remove-control = Remove the control of { $action }
settings-learn-key = Learn a key for { $action }
settings-remove-key = Remove the key of { $action }
settings-reset-action = Reset { $action }
settings-learning-key = Press a key for { $action }… (Escape cancels)
settings-restore-controls = Restore all defaults
settings-move-question = { $what } is used by { $other }. Move it to { $action }?
settings-move = Move
settings-keep = Keep
settings-learning = Press a pedal, key or controller for { $action }…
settings-cancel = Cancel
source-any-channel = any channel
source-channel = channel { $n }
source-cc = CC { $n }, { $channel }
source-note = Note { $note }, { $channel }
source-program = Program { $n }, { $channel }
action-start-stop = Start / stop
action-sync-start = Sync start
action-sync-stop = Sync stop
action-variation = Main { $v }
action-next-variation = Next variation
action-fill = Fill
action-break = Break
action-intro = Intro { $n }
action-ending = Ending { $n }
action-tap-tempo = Tap tempo
action-tempo-up = Tempo up
action-tempo-down = Tempo down
action-transpose-up = Transpose up
action-transpose-down = Transpose down
action-accompaniment = Accompaniment on / off
action-mute = Mute { $part }
action-panic = Panic
action-open-library = Open the library
action-registration = Registration { $n }
action-next-bank = Next registration bank
action-previous-bank = Previous registration bank
action-store-mode = Store mode
action-setlist-next = Next setlist song
action-setlist-previous = Previous setlist song
action-setlist-select = Setlist song { $n }
action-song-play-pause = Song play / pause
action-song-stop = Song stop
action-song-bar-back = Song: previous bar
action-song-bar-forward = Song: next bar
action-rotary-speed = Rotary speaker: slow/fast
action-style-preset = Style preset { $n }
action-song-tempo-up = Song tempo up
action-song-tempo-down = Song tempo down
action-open-songs = Open the songs
action-stage-mode = Stage mode
settings-chord-mode = Chord mode
chord-mode-single = Single finger
chord-mode-fingered = Fingered
chord-mode-full = Full keyboard
settings-chord-window = Chord window (ms)
transport-harmony = Harmony
action-harmony = Harmony on/off
settings-harmony-type = Harmony type
settings-harmony-volume = Harmony volume (%)
settings-echo-repeats = Echo repeats
settings-echo-value = Echo spacing
harmony-duet = Duet
harmony-trio = Trio
harmony-block = Block
harmony-octave = Octave
harmony-echo = Echo
echo-quarter = Quarter note
echo-eighth = Eighth note
echo-triplet-eighth = Eighth-note triplet
echo-sixteenth = Sixteenth note
section-group-pad = PAD
action-pad = Pad { $n }
action-pads-stop = Stop pads
action-record = Record on/off
settings-pad = Pad { $n }
settings-pad-none = (no file)
settings-pad-choose = Choose a file for pad { $n }
settings-pad-choose-short = Choose…
settings-pad-clear = Clear pad { $n }
settings-pad-clear-short = Clear
settings-pad-loop = Loop
settings-pad-follow = Follow the chord
settings-split = Split point
settings-late-fill = Late fill point (fraction of the bar)
settings-tap-taps = Taps for tap tempo
settings-sync-stop = Sync stop
settings-fill-on-change = Fill when the variation changes
settings-tempo-hold = Keep the tempo when a style loads
settings-left-hold = Keep the chord when the left hand lets go
settings-bass-inversion = Bass inversion
settings-tap-starts = Tapping while stopped starts the style
settings-stop-with-ending = Stop plays the ending
settings-sources = Sound libraries
settings-plugins = Plugin instruments (CLAP)
settings-plugins-add-folder = Add plugin folder…
settings-plugins-remove-folder = Remove plugin folder { $folder }
settings-plugins-rescan = Rescan plugins
settings-plugins-scanning = Looking for plugins…
settings-plugins-none = No plugin instruments found yet.
settings-plugins-found = { $count ->
    [one] One plugin instrument found.
   *[other] { $count } plugin instruments found.
}
settings-sounds-guide = Where to find sounds
settings-source-detail = { $sounds } sounds · { $memory } · { $warnings } warnings
settings-remove-source = Remove { $name }
settings-loading = Loading { $file }…
settings-memory = Sample memory: { $used } of { $limit }
settings-substitutions = Substituted style sounds
settings-no-substitutions = Every style sound is found.
settings-choose-sound = Choose sound…
settings-choose-sound-for = Choose a sound for bank { $bank }, program { $program }
picker-title-map = Sound for bank { $bank }, program { $program }
settings-max-voices = Maximum voices
settings-reverb = Reverb
settings-chorus = Chorus
reverb-room = Room
reverb-hall = Hall
reverb-stage = Stage
reverb-plate = Plate
chorus-chorus = Chorus
chorus-flanger = Flanger
picker-sources-in-settings = Sound libraries are in Settings, under Sound.

## Style library
library-title = Library
library-search = Search styles
library-all = All
library-favourites = Favourites
library-all-folders = All folders
library-col-name = Name
library-col-folder = Folder
library-col-tempo = Tempo
library-col-meter = Meter
library-col-song = Song
library-count = { $count ->
    [one] 1 file
   *[other] { $count } files
}
library-indexing = Indexing { $done }/{ $total }
library-failed = { $count ->
    [one] 1 could not be read
   *[other] { $count } could not be read
}
library-no-folders = No library folders yet. Add the folders that hold your styles and MIDI songs.
library-add-folder = Add a folder…
library-no-match = Nothing matches
library-open-file = Open file…
library-toggle-favourite = Favourite { $name }
library-rescan = Rescan
library-search-songs = Search songs
library-search-all = Search styles and songs
library-kind-styles = Styles
library-kind-songs = Songs
library-kind-all = Styles and songs
library-bars = { $bars } bars
library-lyrics = lyrics
library-remove-folder = Remove { $folder }

## Registrations
registration-group = REGISTRATIONS
registration-bank = Bank: { $name }
registration-add-bank = Add a bank
registration-slot = Registration { $n }: { $name }
registration-slot-empty = Registration { $n } (empty)
registration-default-name = Registration { $n }
registration-store-mode = Store
registration-freeze = Freeze
freeze-style = Style, tempo and variation
freeze-sounds = Keyboard sounds
freeze-split = Split and chord mode
freeze-transpose = Transpose
freeze-effects = Effects
registration-name = Registration name
registration-store = Store
registration-cancel = Cancel
settings-slots-per-bank = Registration slots per bank

## Setlists and stage mode
setlist-group = SETLIST
setlist-none = No setlist
setlist-open = Setlists…
setlists-title = Setlists
setlist-new = New setlist
setlist-name = Setlist name
setlist-add-current = Add the current registration
setlist-entry = { $n }. { $bank } · { $slot }: { $name }
setlist-entry-missing = { $n }. { $bank } · { $slot } (not found)
setlist-note = Note for entry { $n }
setlist-note-hint = Note
setlist-text-open = Text for entry { $n }
setlist-text = Text of entry { $n }
setlist-text-hint = Lyrics, chords or cues, shown in stage mode
setlist-move-up = Move entry { $n } up
setlist-move-down = Move entry { $n } down
setlist-remove = Remove entry { $n }
stage-next = Next: { $song }
stage-leave = Leave stage mode
stage-no-song = No song chosen
settings-stage-mode = Stage mode (full screen)

## Song player (Phase 3)
header-song = Song: { $name }
header-song-none = Song…
song-group = SONG
song-play = Play
song-pause = Pause
song-stop = Stop
song-bar-back = Previous bar
song-bar-forward = Next bar
song-position = Bar { $bar } / { $bars }
song-seek = Song position
song-tempo = Tempo { $ratio } %
song-tempo-down = Song tempo down
song-tempo-up = Song tempo up
song-mute = Mute channel { $ch }
song-solo = Solo channel { $ch }
song-style = Back to the style
dialog-song-filter = MIDI songs
settings-lyrics-scale = Lyrics size on stage
lyrics-panel = Lyrics
setlist-entry-song = { $n }. Song: { $name }
setlist-add-song = Add the current song

## Insert effects of the keyboard parts
fx-button = FX
fx-of = { $part } effect: { $kind }
plugin-window-button = View
plugin-window-of = { $part }: plugin window
fx-title = { $part } effect
fx-kind-none = none
fx-kind-rotary = Rotary speaker
fx-kind-amp = Amp
fx-kind-delay = Delay
fx-kind-distortion = Distortion
fx-kind-phaser = Phaser
fx-mix = Mix
fx-rotary-drive = Drive
fx-rotary-balance = Horn/drum
fx-rotary-depth = Depth
fx-amp-drive = Gain
fx-amp-bass = Bass
fx-amp-treble = Treble
fx-amp-level = Output
fx-delay-time = Delay time
fx-delay-feedback = Feedback
fx-delay-ping-pong = Ping-pong
fx-delay-tone = Tone
fx-distortion-drive = Drive
fx-distortion-tone = Tone
fx-distortion-level = Level
fx-distortion-hard = Hard clip
fx-phaser-rate = Rate
fx-phaser-depth = Depth
fx-phaser-feedback = Feedback
fx-phaser-stages = 8 stages
fx-rotary-speed = Speed
fx-rotary-slow = Slow
fx-rotary-fast = Fast
