//! Step entry and the notes it can't edit: chromatic notes and chop slices, which EXTRAfirmware 2.40 and later record
//! on channels of their own, stay in a pattern opened, changed and saved. A scripted session can't put such a pattern
//! on the card: its codec knows pads only. Skipped without the stock file, python3 or the SH cross compiler
//! (see `common`).

use four0four_next_machine::card::{Card, DEFAULT_SIZE};
use four0four_next_machine::clock::ms;
use four0four_next_machine::operate::{format_card, power_on, tap, wait, watch};
use four0four_next_machine::panel::{Button, button};

mod common;
use common::build;

const PATTERN: &str = "/ROLAND/SP-404SX/PTN/PTN00001.BIN";

fn b(name: &str) -> &'static Button {
    button(name).unwrap()
}

#[test]
fn notes_naming_no_pad_are_kept() {
    let Some(build) = build() else { return };
    let mut card =
        format_card(&build.update, Card::formatted_on_pc(DEFAULT_SIZE).unwrap()).unwrap();
    build.install(&mut card);
    let before: [[u8; 8]; 6] = [
        [24, 64, 0x42, 0, 90, 64, 0, 24],   // a chromatic note of bank A
        [24, 47, 0x40, 0, 100, 64, 0, 24],  // pad A1, on step 2
        [0, 48, 0x4C, 0, 80, 64, 1, 4],     // pad A2 as a slice
        [255, 127, 0x8B, 0, 70, 64, 0, 24], // a chromatic note of bank J, by MIDI
        [81, 0x80, 0, 0, 0, 0, 0, 0],       // up to the end of the bar
        [0, 0x8C, 0, 0, 0, 0, 0, 0],
    ];
    let trailer = [0, 1, 0, 0, 0, 0, 0, 0];
    let mut file = before.concat();
    file.extend(trailer);
    card.create_dir("/ROLAND/SP-404SX/PTN").unwrap();
    card.write_file(PATTERN, &file).unwrap();
    let mut m = power_on(&build.update, Some(card), &[]).unwrap();
    m.bus.wsp.set_effects(false);
    wait(&mut m, ms(3200)).unwrap();

    // The menu, step entry, pattern A1.
    m.bus.button(b("FUNC"), true);
    wait(&mut m, ms(100)).unwrap();
    tap(&mut m, b("SUB PAD")).unwrap();
    m.bus.button(b("FUNC"), false);
    let seen = watch(&mut m, ms(1500)).unwrap();
    assert!(seen.iter().any(|d| d.reads("Lib")), "no menu: {seen:?}");
    m.bus.knob(0, 400); // the second of four
    let seen = watch(&mut m, ms(500)).unwrap();
    assert!(seen.iter().any(|d| d.reads("StP")), "not in it: {seen:?}");
    tap(&mut m, b("REC")).unwrap();
    wait(&mut m, ms(500)).unwrap();
    tap(&mut m, b("1")).unwrap();
    let seen = watch(&mut m, ms(1000)).unwrap();
    assert!(seen.iter().any(|d| d.reads(" 1.1")), "not open: {seen:?}");

    // Step 8, for the sample chosen: the first pad in the pattern, not the note before it. Then CANCEL saves.
    tap(&mut m, b("8")).unwrap();
    wait(&mut m, ms(300)).unwrap();
    tap(&mut m, b("CANCEL")).unwrap();
    wait(&mut m, ms(2000)).unwrap();

    let card = &mut m.bus.sdhi.card.as_mut().unwrap().contents;
    let saved = card.read_file(PATTERN).unwrap();
    let saved: Vec<&[u8]> = saved.chunks(8).collect();
    let mut want = before.to_vec();
    want[3][0] = 120; // from tick 48 to the new hit on step 8, at 168
    want.splice(4..5, [[216, 47, 0x40, 0, 127, 64, 0, 24]]); // to the end, at 384
    want.push(trailer);
    assert_eq!(saved, want);
}
