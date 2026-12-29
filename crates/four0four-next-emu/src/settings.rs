//! The host's side of the emulator, chosen by its user: which audio output and MIDI input it uses and how. Kept in
//! `settings.toml` in the user's configuration folder, for the play window and the debugger.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub audio: AudioSettings,
    /// The MIDI port feeding MIDI IN, by name.
    pub midi_in: Option<String>,
    /// Output level, 0 to 1.
    pub volume: f32,
    pub muted: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSettings {
    /// The output device's identifier; none for the system's default.
    pub device: Option<String>,
    /// Frames per second; none for the device's own.
    pub rate: Option<u32>,
    /// Frames the device asks for at a time; none for the device's own.
    pub buffer: Option<u32>,
    /// The sound kept waiting for the device, in ms: less answers sooner, more plays through hold-ups.
    pub latency: u32,
}

/// What [`AudioSettings::latency`] may be.
pub const LATENCY: std::ops::RangeInclusive<u32> = 10..=300;

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            audio: AudioSettings::default(),
            midi_in: None,
            volume: 0.8,
            muted: false,
        }
    }
}

impl Default for AudioSettings {
    fn default() -> AudioSettings {
        AudioSettings {
            device: None,
            rate: None,
            buffer: None,
            latency: 100,
        }
    }
}

impl Settings {
    /// Where they are kept; `None` on a system that names no such folder.
    pub fn path() -> Option<PathBuf> {
        let folder = |name| {
            std::env::var_os(name)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        let config = if cfg!(windows) {
            folder("APPDATA")
        } else if cfg!(target_os = "macos") {
            folder("HOME").map(|h| h.join("Library/Application Support"))
        } else {
            folder("XDG_CONFIG_HOME").or_else(|| folder("HOME").map(|h| h.join(".config")))
        };
        Some(config?.join("404next-emu").join("settings.toml"))
    }

    /// The ones kept, or those from the start; a file that can't be read is said and left alone.
    pub fn load() -> Settings {
        let Some(path) = Settings::path() else {
            return Settings::default();
        };
        Settings::read(&path).unwrap_or_else(|e| {
            eprintln!("{}: {e}; using the default settings", path.display());
            Settings::default()
        })
    }

    fn read(path: &Path) -> Result<Settings, String> {
        let text = match std::fs::read_to_string(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Settings::default()),
            t => t.map_err(|e| e.to_string())?,
        };
        let mut s: Settings = toml::from_str(&text).map_err(|e| e.to_string())?;
        s.volume = if s.volume.is_finite() {
            s.volume.clamp(0.0, 1.0)
        } else {
            Settings::default().volume
        };
        s.audio.latency = s.audio.latency.clamp(*LATENCY.start(), *LATENCY.end());
        Ok(s)
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Settings::path().ok_or("no configuration folder")?;
        self.write(&path)
            .map_err(|e| format!("{}: {e}", path.display()))
    }

    fn write(&self, path: &Path) -> Result<(), String> {
        let text = toml::to_string(self).map_err(|e| e.to_string())?;
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        std::fs::write(path, text).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn they_come_back_as_they_were_kept() {
        let folder = std::env::temp_dir().join(format!("404next-settings-{}", std::process::id()));
        let path = folder.join("new").join("settings.toml");
        assert_eq!(Settings::read(&path), Ok(Settings::default()), "none yet");
        let s = Settings {
            audio: AudioSettings {
                device: Some("alsa:plughw:CARD=X,DEV=0".into()),
                rate: Some(48_000),
                buffer: Some(256),
                latency: 30,
            },
            midi_in: Some("KeyStep 32:KeyStep 32 MIDI 1 24:0".into()),
            volume: 0.5,
            muted: true,
        };
        s.write(&path).unwrap();
        assert_eq!(Settings::read(&path), Ok(s));
        // One that only says some of them, and out of bounds; one that says nothing readable.
        std::fs::write(&path, "volume = 7.0\n[audio]\nlatency = 0\n").unwrap();
        let s = Settings::read(&path).unwrap();
        assert_eq!((s.volume, s.audio.latency, s.muted), (1.0, 10, false));
        std::fs::write(&path, "volume = loud").unwrap();
        assert!(Settings::read(&path).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
