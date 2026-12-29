//! A host MIDI input port feeding the emulated MIDI IN (through midir: ALSA sequencer ports on
//! Linux, CoreMIDI on macOS, WinMM on Windows).
//!
//! Messages arrive on midir's thread and wait in a channel, whichever port they come from. The
//! thread that runs the machine hands them to it between two runs, at the machine time it has
//! reached, so a live session is not deterministic the way a MIDI file is.
//!
//! A port that goes away (a keyboard unplugged) is waited for and connected again.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;
use four0four_next_machine::Machine;
use midir::{Ignore, MidiInput, MidiInputConnection};

/// How often the port is looked for: whether it is still there, or back.
const LOOK: Duration = Duration::from_secs(2);
/// A clock message this recent: the sender's clock runs.
const CLOCK: Duration = Duration::from_millis(500);

/// Hands the messages waiting in `rx` to the machine's MIDI IN.
pub fn feed(rx: &Receiver<Vec<u8>>, m: &mut Machine) {
    while let Ok(bytes) = rx.try_recv() {
        m.bus.midi_in(&bytes);
    }
}

/// What came from the port, for the window.
#[derive(Default)]
struct Seen {
    messages: u64,
    /// The last one that is neither the clock nor active sensing.
    last: Vec<u8>,
    clock: Option<Instant>,
}

impl Seen {
    fn take(&mut self, bytes: &[u8], now: Instant) {
        self.messages += 1;
        match bytes.first() {
            Some(0xF8) => self.clock = Some(now),
            Some(0xFE) | None => {}
            Some(_) => self.last = bytes.to_vec(),
        }
    }
}

/// What a connection's callback holds: where its messages go, and what is shown of them.
type Callback = (Sender<Vec<u8>>, Arc<Mutex<Seen>>);

pub struct MidiPort {
    names: Vec<String>,
    /// The port asked for, there or not.
    wanted: Option<String>,
    connection: Option<MidiInputConnection<Callback>>,
    messages: Sender<Vec<u8>>,
    seen: Arc<Mutex<Seen>>,
    looked: Instant,
    error: String,
}

fn input() -> Result<MidiInput, String> {
    let mut i = MidiInput::new("four0four-next-emu").map_err(|e| e.to_string())?;
    // Clock and active sensing are MIDI too: let everything through.
    i.ignore(Ignore::None);
    Ok(i)
}

/// A port's name without the numbers ALSA ends it with, which change each time it is plugged in.
fn plain(name: &str) -> &str {
    let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    match name.rsplit_once(' ') {
        Some((start, end))
            if end
                .split_once(':')
                .is_some_and(|(a, b)| number(a) && number(b)) =>
        {
            start
        }
        _ => name,
    }
}

/// Which of `names` is the port asked for: the very one, or the one that differs by ALSA's numbers.
fn find(names: &[String], wanted: &str) -> Option<usize> {
    names
        .iter()
        .position(|n| n == wanted)
        .or_else(|| names.iter().position(|n| plain(n) == plain(wanted)))
}

/// A message in words.
fn words(bytes: &[u8]) -> String {
    const NOTES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    let Some(&status) = bytes.first() else {
        return "nothing yet".into();
    };
    let (x, y) = (
        bytes.get(1).copied().unwrap_or(0),
        bytes.get(2).copied().unwrap_or(0),
    );
    let note = || format!("{}{}", NOTES[usize::from(x % 12)], i32::from(x / 12) - 1);
    let what = match status & 0xF0 {
        0x80 => format!("note off {} ({x})", note()),
        0x90 if y == 0 => format!("note off {} ({x})", note()),
        0x90 => format!("note on {} ({x}), velocity {y}", note()),
        0xA0 => format!("key pressure {} ({x}), {y}", note()),
        0xB0 => format!("control change {x}, value {y}"),
        0xC0 => format!("program change {}", x + 1),
        0xD0 => format!("channel pressure {x}"),
        0xE0 => format!("pitch bend {:+}", (i32::from(x) | i32::from(y) << 7) - 8192),
        _ => {
            return match status {
                0xF0 => format!("system exclusive, {} bytes", bytes.len()),
                0xF2 => format!("song position {}", i32::from(x) | i32::from(y) << 7),
                0xFA => "start".into(),
                0xFB => "continue".into(),
                0xFC => "stop".into(),
                _ => format!("{status:02X}"),
            };
        }
    };
    format!("channel {}: {what}", (status & 15) + 1)
}

impl MidiPort {
    /// Connected to the port of this name, now or once it is there; what it sends comes out of the
    /// receiver.
    pub fn new(name: Option<String>) -> (MidiPort, Receiver<Vec<u8>>) {
        let (messages, rx) = channel();
        let mut p = MidiPort {
            names: vec![],
            wanted: None,
            connection: None,
            messages,
            seen: Arc::default(),
            looked: Instant::now(),
            error: String::new(),
        };
        p.refresh();
        p.connect(name);
        (p, rx)
    }

    /// Messages received from the port, for the window.
    pub fn count(&self) -> u64 {
        self.seen().messages
    }

    /// The port asked for.
    pub fn wanted(&self) -> Option<&str> {
        self.wanted.as_deref()
    }

    fn seen(&self) -> std::sync::MutexGuard<'_, Seen> {
        self.seen.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn refresh(&mut self) {
        self.looked = Instant::now();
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

    pub fn connect(&mut self, name: Option<String>) {
        self.connection = None;
        self.error.clear();
        self.wanted = name;
        let Some(name) = &self.wanted else { return };
        let result = (|| {
            let i = input()?;
            let ports = i.ports();
            let names: Vec<String> = ports
                .iter()
                .map(|p| i.port_name(p).unwrap_or_default())
                .collect();
            let port = find(&names, name).ok_or("not connected, waiting for it")?;
            i.connect(
                &ports[port],
                "MIDI IN",
                |_, bytes, (tx, seen): &mut Callback| {
                    seen.lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .take(bytes, Instant::now());
                    drop(tx.send(bytes.to_vec()));
                },
                (self.messages.clone(), self.seen.clone()),
            )
            .map_err(|e| e.to_string())
        })();
        match result {
            Ok(conn) => self.connection = Some(conn),
            Err(e) => self.error = e,
        }
    }

    /// Every frame: sees that the port asked for is still there, or back.
    pub fn watch(&mut self) {
        let Some(name) = self.wanted.clone() else {
            return;
        };
        if self.looked.elapsed() < LOOK {
            return;
        }
        let before = find(&self.names, &name).map(|i| self.names[i].clone());
        self.refresh();
        let now = find(&self.names, &name).map(|i| self.names[i].clone());
        // Another number: it was plugged in again.
        if self.connection.is_none() || before != now {
            self.connect(Some(name));
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("MIDI IN");
            let mut choice = self.wanted.clone();
            egui::ComboBox::from_id_salt("midi port")
                .width(260.0)
                .selected_text(choice.as_deref().unwrap_or("none"))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut choice, None, "none");
                    for n in &self.names {
                        ui.selectable_value(&mut choice, Some(n.clone()), n);
                    }
                });
            if choice != self.wanted {
                self.connect(choice);
            }
            if ui
                .small_button("⟳")
                .on_hover_text("list the ports again")
                .clicked()
            {
                self.refresh();
                self.connect(self.wanted.clone());
            }
        });
        if !self.error.is_empty() {
            ui.colored_label(egui::Color32::LIGHT_RED, &self.error);
        }
        let seen = self.seen();
        let clock = if seen.clock.is_some_and(|t| t.elapsed() < CLOCK) {
            ", clock running"
        } else {
            ""
        };
        ui.label(format!("{} messages{clock}", seen.messages));
        ui.label(format!("last: {}", words(&seen.last)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_is_known_again_by_its_name() {
        let names = [
            "Midi Through:Midi Through Port-0 14:0",
            "Key:Key 1 28:0",
            "Key:Key 2 28:1",
        ]
        .map(String::from);
        assert_eq!(find(&names, "Key:Key 1 24:0"), Some(1));
        assert_eq!(find(&names, "Key:Key 2 28:1"), Some(2));
        assert_eq!(find(&names, "Key:Key 3 24:0"), None);
        // Without such numbers, as on macOS and Windows.
        assert_eq!(plain("KeyStep 32"), "KeyStep 32");
        assert_eq!(plain("Port 1:a"), "Port 1:a");
    }

    #[test]
    fn messages_in_words() {
        for (bytes, want) in [
            (
                &[0x9A, 60, 100][..],
                "channel 11: note on C4 (60), velocity 100",
            ),
            (&[0x99, 36, 0], "channel 10: note off C2 (36)"),
            (&[0xBA, 1, 64], "channel 11: control change 1, value 64"),
            (&[0xEA, 0, 64], "channel 11: pitch bend +0"),
            (&[0xC9, 4], "channel 10: program change 5"),
            (&[0xFA], "start"),
            (&[], "nothing yet"),
        ] {
            assert_eq!(words(bytes), want);
        }
    }

    #[test]
    fn the_clock_does_not_hide_what_was_played() {
        let (mut s, now) = (Seen::default(), Instant::now());
        for bytes in [&[0x90, 60, 1][..], &[0xF8], &[0xFE]] {
            s.take(bytes, now);
        }
        assert_eq!(
            (s.messages, s.last, s.clock),
            (3, vec![0x90, 60, 1], Some(now))
        );
    }
}
