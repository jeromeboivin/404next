//! What the panel showed and the SP-404 played, against machine time: what `script --record` saves, for a program that
//! replays a session in another picture (`tutorials/`). [`crate::operate::wait`] feeds it.

use crate::clock::{CPU_HZ, ms};
use crate::panel::{BUTTONS, KNOBS, Panel};
use crate::wsp::{RATE_1_07, Wsp};

/// How often the panel is looked at.
pub const LOOK: u64 = ms(10);

/// The panel at one time.
#[derive(Debug, Clone, PartialEq, Default)]
struct State {
    /// The lit LEDs, by index in [`BUTTONS`], and how bright, 1 to 20.
    lights: Vec<(usize, u8)>,
    held: Vec<usize>,
    /// CTRL 1 to 3, 0 to 1023.
    knobs: [u16; KNOBS.len()],
    segments: [u8; 3],
}

/// A session's record, from power-on.
#[derive(Debug, Clone, Default)]
pub struct Timeline {
    next: u64,
    end: u64,
    /// Each state, from its time on.
    states: Vec<(u64, State)>,
    cues: Vec<(u64, String)>,
    /// What was played: frame n at n / 44,100 s of machine time.
    pub audio: Vec<[i16; 2]>,
}

fn secs(t: u64) -> f64 {
    t as f64 / CPU_HZ as f64
}

fn list(items: impl Iterator<Item = String>) -> String {
    items.collect::<Vec<_>>().join(",")
}

impl Timeline {
    /// When the panel is to be looked at next.
    pub fn next(&self) -> u64 {
        self.next
    }

    /// Looks at the panel, and takes what the WSP has played.
    pub fn look(&mut self, now: u64, panel: &mut Panel, knobs: &[u16], wsp: &mut Wsp) {
        self.end = now;
        self.next = now + LOOK;
        let played = wsp.take_output();
        if self.audio.is_empty() && !played.is_empty() {
            // The WSP's clock starts a while after power-on.
            let whole = (secs(now) * f64::from(RATE_1_07)).round() as usize;
            self.audio = vec![[0; 2]; whole.saturating_sub(played.len())];
        }
        self.audio.extend(played);
        let mut state = State {
            segments: panel.segments(now),
            ..State::default()
        };
        for (i, b) in BUTTONS.iter().enumerate() {
            if panel.is_held(b) {
                state.held.push(i);
            }
            let level = b.light.map_or(0.0, |l| panel.light(now, l));
            let level = (level.clamp(0.0, 1.0) * 20.0).round() as u8;
            if level > 0 {
                state.lights.push((i, level));
            }
        }
        for (to, (_, input)) in state.knobs.iter_mut().zip(KNOBS) {
            *to = knobs[input];
        }
        if self.states.last().is_none_or(|(_, s)| *s != state) {
            self.states.push((now, state));
        }
    }

    /// Gives this time a name.
    pub fn cue(&mut self, now: u64, name: &str) {
        self.cues.push((now, name.to_string()));
    }

    /// As JSON: `end` and all times in seconds; `cues` by name; `states`, each `[time, lights, held, knobs, segments]`,
    /// with `lights` as name -> 0 to 1, and knobs from 0 to 1.
    pub fn json(&self) -> String {
        let cues = list(
            self.cues
                .iter()
                .map(|(t, n)| format!("[{:.4},{n:?}]", secs(*t))),
        );
        let states = self
            .states
            .iter()
            .map(|(t, s)| {
                let lights = s
                    .lights
                    .iter()
                    .map(|(i, v)| format!("{:?}:{}", BUTTONS[*i].name, f32::from(*v) / 20.0));
                let held = s.held.iter().map(|i| format!("{:?}", BUTTONS[*i].name));
                let knobs = s
                    .knobs
                    .iter()
                    .map(|k| format!("{:.4}", f32::from(*k) / 1023.0));
                let [a, b, c] = s.segments;
                format!(
                    "[{:.4},{{{}}},[{}],[{}],[{a},{b},{c}]]",
                    secs(*t),
                    list(lights),
                    list(held),
                    list(knobs)
                )
            })
            .collect::<Vec<_>>()
            .join(",\n");
        format!(
            "{{\"end\":{:.4},\n\"cues\":[{cues}],\n\"states\":[\n{states}]}}\n",
            secs(self.end)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel::button;

    #[test]
    fn states_are_kept_when_they_change() {
        let (mut t, mut panel, mut wsp) = (Timeline::default(), Panel::new(), Wsp::new());
        let mut knobs = [0u16; 8];
        t.look(0, &mut panel, &knobs, &mut wsp);
        t.look(LOOK, &mut panel, &knobs, &mut wsp);
        panel.press(button("REC").unwrap());
        t.cue(LOOK, "a \"quoted\" name");
        t.look(2 * LOOK, &mut panel, &knobs, &mut wsp);
        panel.release(button("REC").unwrap());
        knobs[KNOBS[2].1] = 1023;
        t.look(3 * LOOK, &mut panel, &knobs, &mut wsp);
        assert_eq!(t.next(), 4 * LOOK);
        assert_eq!(
            t.json(),
            "{\"end\":0.0300,\n\"cues\":[[0.0100,\"a \\\"quoted\\\" name\"]],\n\"states\":[\n\
             [0.0000,{},[],[0.0000,0.0000,0.0000],[0,0,0]],\n\
             [0.0200,{},[\"REC\"],[0.0000,0.0000,0.0000],[0,0,0]],\n\
             [0.0300,{},[],[0.0000,0.0000,1.0000],[0,0,0]]]}\n"
        );
    }
}
