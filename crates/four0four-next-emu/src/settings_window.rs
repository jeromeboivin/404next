//! The play window's settings: the audio output and the MIDI input of the host, and how they are used
//! ([`Settings`], kept as soon as they change).

use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, RichText};

use crate::audio_out::{AudioFeed, AudioOut, Device, Output, outputs};
use crate::midi_port::MidiPort;
use crate::settings::{AudioSettings, LATENCY, Settings};

const RATES: [u32; 4] = [44_100, 48_000, 88_200, 96_000];
const BUFFERS: [u32; 6] = [64, 128, 256, 512, 1024, 2048];
/// How long the settings stay as they are before they are kept: a slider changes them every frame.
const SETTLED: Duration = Duration::from_millis(500);

pub struct SettingsWindow {
    pub open: bool,
    pub settings: Settings,
    pub midi: MidiPort,
    device: Device,
    /// What the device plays with now: the latency's slider applies once it is let go.
    playing: AudioSettings,
    outputs: Vec<Output>,
    listed: bool,
    /// The settings as last kept, and when they last changed since.
    kept: Settings,
    changed: Option<Instant>,
    error: Option<String>,
}

/// What the window tells about the machine.
pub struct Counters<'a> {
    pub midi: &'a str,
    pub dropouts: &'a str,
}

impl SettingsWindow {
    /// Opens the output and the port the settings name.
    pub fn new(settings: Settings) -> (SettingsWindow, AudioFeed, Receiver<Vec<u8>>) {
        let AudioOut { device, feed } = AudioOut::open(&settings.audio);
        let (midi, midi_in) = MidiPort::new(settings.midi_in.clone());
        let w = SettingsWindow {
            open: false,
            midi,
            device,
            playing: settings.audio.clone(),
            outputs: vec![],
            listed: false,
            kept: settings.clone(),
            changed: None,
            error: None,
            settings,
        };
        (w, feed, midi_in)
    }

    /// Shows the window if it is open. Where the sound goes from now on, if that changed.
    pub fn show(&mut self, ctx: &egui::Context, counters: Counters) -> Option<AudioFeed> {
        self.midi.watch();
        let mut open = self.open;
        let mut feed = None;
        egui::Window::new("Settings")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_pos([40.0, 60.0])
            .show(ctx, |ui| {
                ui.label(RichText::new("Audio").strong());
                feed = self.audio(ui);
                ui.label(counters.dropouts);
                ui.separator();
                ui.label(RichText::new("MIDI").strong());
                self.midi.ui(ui);
                ui.label(counters.midi);
                if let Some(e) = &self.error {
                    ui.separator();
                    ui.colored_label(Color32::LIGHT_RED, format!("not kept: {e}"));
                }
            });
        self.open = open;
        self.settings.midi_in = self.midi.wanted().map(String::from);
        self.keep();
        feed
    }

    fn audio(&mut self, ui: &mut egui::Ui) -> Option<AudioFeed> {
        let mut again = false;
        if !self.listed {
            self.listed = true;
            self.list();
        }
        let s = &mut self.settings;
        let a = &mut s.audio;
        let number = |n: Option<u32>, unit: &str| match n {
            None => "the device's own".to_string(),
            Some(n) => format!("{n} {unit}"),
        };
        let mut settled = true;
        egui::Grid::new("audio").num_columns(2).show(ui, |ui| {
            ui.label("Output");
            ui.horizontal(|ui| {
                let name = match &a.device {
                    None => "the system's default".to_string(),
                    Some(id) => self
                        .outputs
                        .iter()
                        .find(|o| o.id == *id)
                        .map_or(id.clone(), |o| o.name.clone()),
                };
                egui::ComboBox::from_id_salt("output")
                    .width(260.0)
                    .selected_text(name)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut a.device, None, "the system's default");
                        for o in &self.outputs {
                            ui.selectable_value(&mut a.device, Some(o.id.clone()), &o.name);
                        }
                    });
                again = ui
                    .small_button("⟳")
                    .on_hover_text("list the outputs and open this one again")
                    .clicked();
            });
            ui.end_row();
            for (label, unit, value, choices) in [
                ("Sample rate", "Hz", &mut a.rate, &RATES[..]),
                ("Buffer", "frames", &mut a.buffer, &BUFFERS[..]),
            ] {
                ui.label(label);
                egui::ComboBox::from_id_salt(label)
                    .selected_text(number(*value, unit))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(value, None, number(None, unit));
                        for &n in choices {
                            ui.selectable_value(value, Some(n), number(Some(n), unit));
                        }
                    });
                ui.end_row();
            }
            ui.label("Latency");
            let slider = ui
                .add(egui::Slider::new(&mut a.latency, LATENCY).suffix(" ms"))
                .on_hover_text("less answers a pad or a key sooner; more has fewer gaps");
            settled = !slider.dragged() && !slider.has_focus();
            ui.end_row();
            ui.label("Volume");
            ui.horizontal(|ui| {
                ui.add(egui::Slider::new(&mut s.volume, 0.0..=1.0));
                ui.checkbox(&mut s.muted, "mute");
            });
            ui.end_row();
        });
        if again {
            self.list();
        }
        let feed = (again || (settled && self.settings.audio != self.playing)).then(|| {
            self.playing = self.settings.audio.clone();
            // The old one first: a device may take one user at a time.
            drop(std::mem::replace(&mut self.device, Device::none()));
            let out = AudioOut::open(&self.playing);
            self.device = out.device;
            out.feed
        });
        if !self.device.description.is_empty() {
            ui.label(&self.device.description);
        }
        if let Some(e) = &self.device.error {
            ui.colored_label(Color32::LIGHT_RED, e);
        }
        feed
    }

    fn list(&mut self) {
        match outputs() {
            Ok(o) => self.outputs = o,
            Err(e) => self.error = Some(e),
        }
    }

    /// Keeps the settings once they have stayed the same for a moment.
    fn keep(&mut self) {
        if self.settings == self.kept {
            self.changed = None;
            return;
        }
        if self.changed.get_or_insert_with(Instant::now).elapsed() < SETTLED {
            return;
        }
        self.save();
    }

    fn save(&mut self) {
        self.error = self.settings.save().err();
        self.kept = self.settings.clone();
        self.changed = None;
    }
}

impl Drop for SettingsWindow {
    fn drop(&mut self) {
        if self.settings != self.kept {
            self.save();
        }
    }
}
