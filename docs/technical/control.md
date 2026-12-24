# Control input

`fk_control::InputHub` is fed by every MIDI port's callback. A message
bound in `controls.bindings` becomes a `ControlEvent::Action` for the
conductor and does not reach the render (a continuous action, a drawbar
or a part or channel volume, gets `ControlEvent::Value` with every value of its controller instead); a controller is read as a
switch (on at `controls.switch_threshold`, off below it minus
`controls.switch_hysteresis`), and a press within
`controls.switch_debounce_ms` of the last release is a bouncing contact,
so a pedal triggers once per press. While
learning, the next press is reported as `ControlEvent::Learned`.
Everything else goes to the render through a sink the app wires to the
render's input queue; refused messages are counted (`input_dropped`), as
are control events the conductor's channel refuses. Each port's held
keys, damper, sostenuto and soft pedals and pitch bend are tracked, and
`port_lost` releases them; releases the render's queue refuses are kept
and sent again by `retry_pending`, at the next message, port loss or
rescan. The app's own keyboards (the on-screen keyboard played with the
mouse, `ui/keyboard.rs`, and the computer keyboard as a piano,
`ui/computer_keys.rs`, switched by `ui.computer_keyboard_notes`) send
through `Controller::play` to `InputHub::play`, which tracks their held
notes apart from the ports and bypasses the bindings (the player meant a
note); `release_local` lets them go when the window loses the focus.
While the computer keyboard plays, the shortcuts on its keys rest.

`fk_control::Ports` runs on the services thread: every `midi.rescan_ms`
it opens the ports in `midi.inputs` (every port but pass-through ports
when unset), closes a vanished port (releasing what it held,
`ControlEvent::PortLost`) and reopens a returning one
(`ControlEvent::PortFound`). A port is known by its name and the
system's id (`PortId`): the same name with a new id is a device plugged
in again between rescans, and is closed and reopened. The system's ports sit behind `MidiSystem`:
`MidirSystem` in the app, a fake in tests. The default computer-keyboard
shortcuts are in `controls.shortcuts` (Space start/stop, F1–F4 Main
A–D, F5 fill, F6 break, F7 intro, F8 ending, F9 tap tempo, arrows for
tempo and transpose, Escape Panic, L open the library, 1–8 registration
slots, Page Up / Page Down previous / next bank, S store mode, `.` / `,`
next / previous setlist song, F11 stage mode, Home song stop, J / K
song bar back / forward, M open the library on songs, R rotary speed).
