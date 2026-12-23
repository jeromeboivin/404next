//! The pattern render (`firmware/src/firmware/render`, `docs/plans/pattern-render-milestone.md`): what lands on the pad is
//! what 1.07 plays, sample for sample. The page itself is in the scripted sessions (`firmware/tests/scripts/render-*`).
//! Skipped without the stock file, python3 or the SH cross compiler (see `common`).

mod common;
#[path = "common/render_kit.rs"]
mod render_kit;
use common::build;
use four0four_next_machine::clock::ms;
use four0four_next_machine::operate::wait;
use render_kit::*;

/// A pad of each kind, a hit of each on its beat, and time for it to end before the next: 1.07 starts a note at the
/// first block after a millisecond's interrupt, so two notes are never exactly as far apart twice.
fn kinds() -> Vec<Sound<'static>> {
    let s = |pad, seed: u32, channels| {
        Sound::new(
            pad,
            sound(seed, 200.0 * f64::from(seed), 0.3, channels, 9000.0),
        )
    };
    vec![
        s("A1", 1, 1),
        s("A2", 2, 2),
        Sound {
            reverse: true,
            ..s("A3", 3, 2)
        },
        Sound {
            gate: true,
            looped: true,
            ..Sound::new("A4", sound(4, 800.0, 0.1, 1, 9000.0))
        },
        Sound {
            gate: true,
            ..Sound::new("A5", sound(5, 700.0, 1.0, 2, 9000.0))
        },
        Sound {
            modify: Some(1000),
            ..s("A6", 6, 2)
        },
        Sound {
            modify: Some(1400),
            ..s("A7", 7, 1)
        },
        Sound {
            speed: 24,
            ..s("A8", 8, 2)
        },
        Sound {
            speed: -10,
            ..s("A9", 9, 1)
        },
        Sound {
            pan: -40,
            ..s("A10", 10, 1)
        },
        Sound {
            pan: 25,
            ..s("A11", 11, 2)
        },
        Sound {
            level: 60,
            ..s("A12", 12, 2)
        },
    ]
}

#[test]
fn every_kind_of_pad_is_rendered_as_1_07_plays_it() {
    let Some(build) = build() else { return };
    let hits = [
        "A1@1.1.1",
        "A2@1.2.1",
        "A3@1.3.1",
        "A4@1.4.1:60",
        "A5@2.1.1:70",
        "A6@2.2.1",
        "A7@2.3.1",
        "A8@2.4.1",
        "A9@3.1.1",
        "A10@3.2.1",
        "A11@3.3.1",
        "A12@3.4.1",
        // A chord: three pads at once.
        "A1@4.1.1",
        "A3@4.1.1",
        "A11@4.1.1",
    ];
    let card = card(build, &kinds(), &[(4, &hits)]);
    let mut m = power(build, card);
    let p = played(&mut m, 1, 8.6);
    let r = rendered(&mut m, 1, 1, "B1");
    assert_eq!(r.len(), 16 * BEAT);
    let start = first(&p, 0);
    for beat in 0..12 {
        // From just before the beat, in both.
        let near = |start: usize| (start + beat * BEAT).saturating_sub(400);
        let (a, c) = (first(&r, near(first(&r, 0))), first(&p, near(start)));
        let n = r[a..a + BEAT - 1500]
            .iter()
            .rposition(|f| *f != [0, 0])
            .unwrap();
        assert!(n > 5000, "beat {beat}: {n} frames only");
        // A pad let go (GATE) begins to fade at a block of its own, in one and in the other.
        let n = if beat == 3 || beat == 4 { n - 1000 } else { n };
        assert_eq!(alike(&r[a..], &p[c..], n), n, "beat {beat}, of {n} frames");
        assert!(a.abs_diff(beat * BEAT) < 34, "beat {beat} at {a}");
    }
    // The chord: 1.07 starts its notes one after the other, a few blocks apart, when it plays; a render has them all in
    // one block. Each of its voices is the pad as rendered alone, and as played alone.
    let one = |v: &[Frame], beat: usize| {
        let at = first(v, (first(v, 0) + beat * BEAT).saturating_sub(400)) / 32 * 32;
        v[at..at + 14_000].to_vec()
    };
    let voices = [0, 2, 10].map(|beat| one(&r, beat));
    let mix = |late: [usize; 3], i: usize| {
        [0, 1].map(|c| {
            (0..3)
                .map(|v| i.checked_sub(late[v] * 32).map_or(0, |i| voices[v][i][c]))
                .sum()
        })
    };
    let at = first(&r, 12 * BEAT - 400) / 32 * 32;
    assert!(
        (0..13_000).all(|i| r[at + i] == mix([0; 3], i)),
        "the chord, rendered"
    );
    let from = first(&p, start + 12 * BEAT - 400);
    let found = (0..12 * 12 * 12).any(|k| {
        let late = [k % 12, k / 12 % 12, k / 144];
        (0..32).any(|d| (0..13_000).all(|i| p.get(from + i - d.min(from)) == Some(&mix(late, i))))
    });
    assert!(found, "the chord, played");
    assert!(r[13 * BEAT..].iter().all(|f| *f == [0, 0]));
}

/// The render's last frames, then its first: what a pad that loops plays over the seam.
fn seam(r: &[Frame], from: usize) -> Vec<Frame> {
    [&r[from..], &r[..from]].concat()
}

/// Exactly as long as its passes, at a tempo that makes no pass a whole number of blocks, and what still rings at the end
/// goes on over the start as 1.07 plays it into the next pass.
#[test]
fn the_pad_loops_as_the_pattern_does() {
    let Some(build) = build() else { return };
    let long = Sound::new("A1", sound(20, 300.0, 1.2, 2, 9000.0));
    let short = Sound::new("A2", sound(21, 900.0, 0.2, 1, 9000.0));
    let card = card(build, &[long, short], &[(1, &["A2@1.2.3", "A1@1.4.1"])]);
    let mut m = power(build, card);
    set_tempo(&mut m, 11_830);
    let len = |passes: u64| ((384 * passes * 2_756_250 + 5915) / 11_830) as usize;
    let beat = len(1) / 4;
    let p = played(&mut m, 1, 4.6);
    for (passes, to) in [(1u32, "B1"), (2, "B2")] {
        let r = rendered(&mut m, 1, passes, to);
        assert_eq!(r.len(), len(passes.into()));
        // The long sound, from the last pass's fourth beat to its end in the next.
        let s = seam(&r, first(&r, r.len() - beat - 100));
        let from = first(&p, first(&p, 0) + beat * 3 / 2 - 400);
        let n = 52_000;
        assert_eq!(alike(&s, &p[from..], n), n, "{passes} passes");
        assert!(s[53_000..53_600].iter().all(|f| *f == [0, 0]));
    }
    // The pattern and the tempo chosen before are back.
    assert_eq!(tempo(&m), (11_830, 11_830));
}

/// What still rings is added to the notes of the start, and nothing else is.
#[test]
fn what_rings_is_added_to_the_start() {
    let Some(build) = build() else { return };
    let long = Sound::new("A1", sound(20, 300.0, 1.2, 2, 9000.0));
    let short = Sound::new("A2", sound(21, 900.0, 0.2, 1, 9000.0));
    let card = card(
        build,
        &[long, short],
        &[
            (1, &["A1@1.4.1"]),
            (1, &["A2@1.1.1"]),
            (1, &["A2@1.1.1", "A1@1.4.1"]),
        ],
    );
    let mut m = power(build, card);
    let [ring, note, both] = [1, 2, 3].map(|n| rendered(&mut m, n, 1, &format!("B{n}")));
    assert!(first(&ring, 0) < 40 && first(&note, 0) < 40);
    let sum = |i: usize| [0, 1].map(|c| ring[i][c] + note[i][c]);
    assert!((0..both.len()).all(|i| both[i] == sum(i)));
}

/// A sound cut short: by its mute group, by its own pad struck again, and by itself in the next pass.
#[test]
fn a_sound_cut_short_is_cut_where_1_07_cuts_it() {
    let Some(build) = build() else { return };
    let s = |pad, seed, group| Sound {
        group,
        ..Sound::new(pad, sound(seed, 400.0, 2.7, 2, 7000.0))
    };
    let card = card(
        build,
        &[s("A1", 30, 1), s("A2", 31, 1), s("A3", 32, 0)],
        &[
            // A1 cut by A2, and A2 by A1 in the next pass.
            (1, &["A1@1.1.1", "A2@1.3.1"]),
            // Struck again three times, and in the next pass.
            (1, &["A3@1.1.1", "A3@1.2.1", "A3@1.3.1"]),
            // Once a pass, longer than a pass.
            (1, &["A3@1.3.1"]),
        ],
    );
    let mut m = power(build, card);
    let cases: [(&[usize], &str); 3] = [(&[0, 2], "B1"), (&[0, 1, 2], "B2"), (&[2], "B3")];
    for (i, (beats, to)) in cases.into_iter().enumerate() {
        let n = i as u8 + 1;
        let p = played(&mut m, n, 6.4);
        let r = rendered(&mut m, n, 1, to);
        assert_eq!(r.len(), 4 * BEAT);
        // From the third pass, by when the pattern does the same each time.
        let start = first(&p, 0) + 4 * BEAT - beats[0] * BEAT;
        for (k, &beat) in beats.iter().enumerate() {
            let next = beats.get(k + 1).map_or(4 + beats[0], |b| *b);
            // Clear of the fade of the sound before, and of its own.
            let (skip, n) = (2400, (next - beat) * BEAT - 2400 - 400);
            let s = seam(&r, beat * BEAT + skip);
            let near = start + beat * BEAT + skip;
            let most = (near - 400..near + 400)
                .map(|c| alike(&s, &p[c..], n))
                .max();
            assert_eq!(most, Some(n), "{to}, beat {beat}");
        }
    }
}

/// The notes the fork adds to a pattern: the slices of a chopped pad, and chromatic notes, one at a time and in chords.
#[test]
fn slices_and_chromatic_notes_are_rendered() {
    let Some(build) = build() else { return };
    let sounds = [
        Sound::new("A1", sound(40, 300.0, 1.6, 2, 9000.0)),
        Sound::new("C1", sound(41, 500.0, 0.3, 1, 6000.0)),
        Sound::new("D1", sound(42, 500.0, 0.3, 1, 6000.0)),
    ];
    let mut card = card(build, &sounds, &[]);
    let info = card.read_file("ROLAND/SP-404SX/SMPL/PAD_INFO.BIN").unwrap();
    // Banks C and D chromatic, mono and polyphonic: the source's pad, the MIDI channel, the mode, the fingerprint.
    let mut chroma = [b"CHR1".as_slice(), &[0; 40]].concat();
    for (bank, mode) in [(2usize, 2u8), (3, 10)] {
        let source = bank * 12;
        let entry = [
            source as u8 + 1,
            bank as u8,
            mode,
            fingerprint(&info[source * 32..][..32]),
        ];
        chroma[4 + bank * 4..][..4].copy_from_slice(&entry);
    }
    card.write_file("ROLAND/SP-404SX/SMPL/CHROMA.BIN", &chroma)
        .unwrap();
    put_records(
        &mut card,
        1,
        &[
            [96, 48, 0x4C, 0, 127, 64, 0, 90], // slice A2
            [96, 50, 0x4C, 0, 127, 64, 0, 90], // slice A4
            [96, 55, 0x44, 0, 127, 64, 0, 60], // bank C, five semitones down
            [96, 67, 0x44, 0, 127, 64, 0, 60], // and seven up
            [0, 60, 0x45, 0, 127, 64, 0, 60],  // bank D: a chord
            [96, 64, 0x45, 0, 127, 64, 0, 60],
            [96, 64, 0x45, 0, 127, 64, 0, 60], // each of its notes alone
            [96, 60, 0x45, 0, 127, 64, 0, 60],
            [96, 0x80, 0, 0, 0, 0, 0, 0],
            [0, 0x8C, 0, 0, 0, 0, 0, 0],
            [0, 2, 0, 0, 0, 0, 0, 0],
        ],
    );
    let mut m = power(build, card);
    chop(&mut m, "1", 4);
    let p = played(&mut m, 1, 4.6);
    let r = rendered(&mut m, 1, 1, "B1");
    assert_eq!(r.len(), 8 * BEAT);
    let start = first(&p, 0);
    for beat in [0, 1, 2, 3, 5, 6] {
        let a = first(&r, (beat * BEAT).saturating_sub(400));
        let c = first(&p, start + (beat * BEAT).saturating_sub(400));
        assert!(a.abs_diff(beat * BEAT) < 40, "beat {beat} at {a}");
        assert_eq!(alike(&r[a..], &p[c..], 8000), 8000, "beat {beat}");
    }
    let chord = first(&r, 4 * BEAT - 400) / 32 * 32;
    let alone = [6, 5].map(|beat| first(&r, beat * BEAT - 400) / 32 * 32);
    let sum = |i: usize| [0, 1].map(|c| r[alone[0] + i][c] + r[alone[1] + i][c]);
    assert!((0..8000).all(|i| r[chord + i] == sum(i)), "the chord");
}

/// Longer than what is kept in memory: at 120 BPM a pass of four bars is a whole number of blocks, so with what rings
/// wrapped onto the start every pass is the same, to the last bit.
#[test]
fn every_pass_is_the_same() {
    let Some(build) = build() else { return };
    let s = |pad, seed, seconds| Sound::new(pad, sound(seed, 300.0, seconds, 2, 6000.0));
    let hits = [
        "A1@1.1.1", "A2@1.2.3", "A1@2.3.1", "A3@3.1.2", "A2@4.2.1", "A3@4.4.1",
    ];
    let card = card(
        build,
        &[s("A1", 50, 2.5), s("A2", 51, 1.8), s("A3", 52, 0.9)],
        &[(4, &hits)],
    );
    let mut m = power(build, card);
    let one = rendered(&mut m, 1, 1, "B1");
    let four = rendered(&mut m, 1, 4, "B2");
    let pass = 16 * BEAT;
    assert_eq!((one.len(), four.len()), (pass, 4 * pass));
    for (i, v) in four.chunks(pass).enumerate() {
        assert_eq!(alike(v, &one, pass), pass, "pass {}", i + 1);
    }
}

/// The pad as 1.07 plays it, held: the render over and over with no gap, before and after a power cycle. A1 is as long as
/// the render and has a speed of its own, which the fork would give any new sample like it (render.c, VARI_TAB).
#[test]
fn the_pad_plays_what_was_rendered() {
    let Some(build) = build() else { return };
    let long = Sound::new("A2", sound(60, 300.0, 1.2, 2, 9000.0));
    let alike_one = Sound {
        speed: 24,
        ..Sound::new("A1", sound(61, 300.0, 2.0, 2, 9000.0))
    };
    let card = card(build, &[alike_one, long], &[(1, &["A2@1.2.1", "A2@1.4.2"])]);
    let mut m = power(build, card);
    let r = rendered(&mut m, 1, 1, "B1");
    press(&mut m, &["BANK B/G", "1"]);
    wait(&mut m, ms(500)).unwrap();
    let mut n = m.clone();
    for cycled in [false, true] {
        if cycled {
            wait(&mut n, ms(5000)).unwrap();
            let card = n.bus.sdhi.remove().unwrap();
            n = power(build, card);
            press(&mut n, &["BANK B/G"]);
        }
        wait(&mut n, ms(1000)).unwrap();
        n.bus.wsp.take_output();
        n.bus.button(b("1"), true);
        wait(&mut n, ms(5000)).unwrap();
        n.bus.button(b("1"), false);
        wait(&mut n, ms(500)).unwrap();
        let p = n.bus.wsp.take_output();
        // Over the seam twice, once 1.07 has faded it in.
        let from = first(&r, BEAT - 400) + 300;
        // The mixer's 127 of 1024 at a pad's full level, then the times 8 of the output.
        let level = |v: i16| ((i32::from(v) * 127) >> 10) as i16 * 8;
        let s: Vec<Frame> = r
            .iter()
            .cycle()
            .skip(from)
            .map(|f| f.map(level))
            .take(2 * r.len())
            .collect();
        let start = first(&p, 0);
        let near = (start..start + BEAT + 800).find(|&c| alike(&s, &p[c..], 500) == 500);
        let c = near.expect("the render isn't heard");
        assert_eq!(
            alike(&s, &p[c..], s.len()),
            s.len(),
            "power cycle: {cycled}"
        );
        let rec = record(&mut n, "B1");
        assert_eq!(
            (rec[16], rec[18], rec[19], rec[20], rec[23]),
            (127, 1, 1, 0, 0),
            "{rec:?}"
        );
    }
}
