//! The system's MIDI inputs through midir (ALSA, WinMM, Core MIDI).

use std::sync::Arc;

use midir::{MidiInput, MidiInputConnection};

use crate::input::InputHub;
use crate::ports::{MidiSystem, PortConnection};

const CLIENT: &str = "fauste-keys";

pub struct MidirSystem;

struct Connection(#[allow(dead_code)] MidiInputConnection<()>);

impl PortConnection for Connection {}

impl MidiSystem for MidirSystem {
    fn ports(&mut self) -> Vec<String> {
        let Ok(input) = MidiInput::new(CLIENT) else {
            return Vec::new();
        };
        input
            .ports()
            .iter()
            .filter_map(|p| input.port_name(p).ok())
            .collect()
    }

    fn open(
        &mut self,
        name: &str,
        port: usize,
        hub: Arc<InputHub>,
    ) -> Result<Box<dyn PortConnection>, String> {
        let input = MidiInput::new(CLIENT).map_err(|e| e.to_string())?;
        let found = input
            .ports()
            .into_iter()
            .find(|p| input.port_name(p).ok().as_deref() == Some(name))
            .ok_or_else(|| format!("no MIDI input named {name:?}"))?;
        let conn = input
            .connect(
                &found,
                "fauste-keys-in",
                move |stamp, bytes, _| hub.receive(port, bytes, stamp),
                (),
            )
            .map_err(|e| e.to_string())?;
        Ok(Box::new(Connection(conn)))
    }
}
