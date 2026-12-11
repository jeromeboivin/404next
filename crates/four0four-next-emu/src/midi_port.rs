//! A host MIDI input port feeding the emulated MIDI IN (through midir: ALSA sequencer ports on
//! Linux, CoreMIDI on macOS, WinMM on Windows).
//!
//! Messages arrive on midir's thread and wait in a channel. The window hands them to the
//! machine once per frame, at the machine time it has reached, so a live session is not
//! deterministic the way a MIDI file is.

use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui;
use four0four_next_machine::Machine;
use midir::{Ignore, MidiInput, MidiInputConnection};

pub struct MidiPort {
    names: Vec<String>,
    selected: Option<String>,
    connection: Option<MidiInputConnection<Sender<Vec<u8>>>>,
    messages: Receiver<Vec<u8>>,
    /// Messages received from the port, for the window.
    pub count: u64,
    error: String,
}

impl Default for MidiPort {
    fn default() -> Self {
        let (_, messages) = channel();
        let mut p = MidiPort {
            names: vec![],
            selected: None,
            connection: None,
            messages,
            count: 0,
            error: String::new(),
        };
        p.refresh();
        p
    }
}

fn input() -> Result<MidiInput, String> {
    let mut i = MidiInput::new("four0four-next-emu").map_err(|e| e.to_string())?;
    // Clock and active sensing are MIDI too: let everything through.
    i.ignore(Ignore::None);
    Ok(i)
}

impl MidiPort {
    fn refresh(&mut self) {
        match input() {
            Ok(i) => {
                self.names = i
                    .ports()
                    .iter()
                    .filter_map(|p| i.port_name(p).ok())
                    .collect();
                self.error.clear();
            }
            Err(e) => self.error = e,
        }
    }

    fn connect(&mut self, name: Option<String>) {
        self.connection = None;
        self.selected = None;
        let Some(name) = name else { return };
        let result = (|| {
            let i = input()?;
            let port = i
                .ports()
                .into_iter()
                .find(|p| i.port_name(p).ok().as_deref() == Some(&name))
                .ok_or("the port is gone")?;
            let (tx, rx) = channel();
            let conn = i
                .connect(
                    &port,
                    "MIDI IN",
                    |_, bytes, tx| drop(tx.send(bytes.to_vec())),
                    tx,
                )
                .map_err(|e| e.to_string())?;
            Ok::<_, String>((conn, rx))
        })();
        match result {
            Ok((conn, rx)) => {
                self.connection = Some(conn);
                self.messages = rx;
                self.selected = Some(name);
                self.error.clear();
            }
            Err(e) => self.error = format!("{name}: {e}"),
        }
    }

    /// Hands the messages received since the last frame to the machine's MIDI IN.
    pub fn feed(&mut self, m: &mut Machine) {
        while let Ok(bytes) = self.messages.try_recv() {
            m.bus.midi_in(&bytes);
            self.count += 1;
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("MIDI IN");
            let mut choice = self.selected.clone();
            egui::ComboBox::from_id_salt("midi port")
                .selected_text(choice.as_deref().unwrap_or("none"))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut choice, None, "none");
                    for n in &self.names {
                        ui.selectable_value(&mut choice, Some(n.clone()), n);
                    }
                });
            if choice != self.selected {
                self.connect(choice);
            }
            if ui
                .small_button("⟳")
                .on_hover_text("list the ports again")
                .clicked()
            {
                self.refresh();
            }
            ui.label(format!("{} messages", self.count));
        });
        if !self.error.is_empty() {
            ui.colored_label(egui::Color32::LIGHT_RED, &self.error);
        }
    }
}
