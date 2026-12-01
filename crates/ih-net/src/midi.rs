use crate::Action;

fn decode(message: &[u8]) -> Option<Action> {
    match message {
        [0x90, 0, 1..=127] => Some(Action::Next),
        [0x90, 1, 1..=127] => Some(Action::Previous),
        [0x90, 5, 1..=127] => Some(Action::Take),
        [0x92, 0, 1..=127] => Some(Action::Black),
        _ => None,
    }
}

#[cfg(windows)]
mod device {
    use super::decode;
    use crate::Action;
    use midir::{MidiInput, MidiInputConnection};
    use tokio::sync::mpsc;

    pub struct Midi {
        _connection: MidiInputConnection<()>,
        name: String,
    }

    impl Midi {
        pub fn start(index: usize) -> Result<(Self, mpsc::Receiver<Action>), String> {
            let input = MidiInput::new("Iglesia Hub").map_err(|error| error.to_string())?;
            let ports = input.ports();
            let Some(port) = ports.get(index) else {
                let names = ports
                    .iter()
                    .enumerate()
                    .filter_map(|(i, port)| Some(format!("{i}: {}", input.port_name(port).ok()?)))
                    .collect::<Vec<_>>();
                return Err(if names.is_empty() {
                    "no hay entradas MIDI".to_owned()
                } else {
                    format!(
                        "entrada MIDI {index} no disponible. Entradas: {}",
                        names.join(", ")
                    )
                });
            };
            let name = input.port_name(port).map_err(|error| error.to_string())?;
            let (actions, commands) = mpsc::channel(32);
            let connection = input
                .connect(
                    port,
                    "Iglesia Hub",
                    move |_, message, _| {
                        if let Some(action) = decode(message) {
                            let _ = actions.try_send(action);
                        }
                    },
                    (),
                )
                .map_err(|error| error.to_string())?;
            Ok((
                Self {
                    _connection: connection,
                    name,
                },
                commands,
            ))
        }

        pub fn name(&self) -> &str {
            &self.name
        }
    }
}

#[cfg(windows)]
pub use device::Midi;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_positive_note_on_messages_control_the_console() {
        assert_eq!(decode(&[0x90, 0, 120]), Some(Action::Next));
        assert_eq!(decode(&[0x90, 1, 1]), Some(Action::Previous));
        assert_eq!(decode(&[0x90, 5, 120]), Some(Action::Take));
        assert_eq!(decode(&[0x92, 0, 127]), Some(Action::Black));
        assert_eq!(decode(&[0x90, 1, 0]), None);
        assert_eq!(decode(&[0x80, 0, 100]), None);
        assert_eq!(decode(&[0x91, 0, 100]), None);
        assert_eq!(decode(&[0x90, 0]), None);
    }
}
