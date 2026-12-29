//! Backups with the sidechain's settings and the drums' bank (`docs/plans/v3.10-milestone.md`, stage 6): what a Save
//! packs, what a Load brings back and uses at once, and what an older backup, a missing file or folder and a full card
//! do. The scripted sessions cover the ordinary way (`backup-keeps-the-sidechain-and-the-drums.toml`); these need
//! the card read or changed between two steps. Skipped when `official/` does not hold the stock file, or when python3
//! or the SH cross compiler is missing (see `common`).

use std::sync::OnceLock;

use four0four_next_machine::Machine;
use four0four_next_machine::card::{Card, DEFAULT_SIZE};
use four0four_next_machine::clock::ms;
use four0four_next_machine::operate::{display, format_card, lit, power_on, tap, wait};
use four0four_next_machine::panel::{Button, button};
use four0four_next_pads::{Audio, PadId, Pads};

mod common;
use common::{Build, build, root};

const SIDECHAIN: &str = "/ROLAND/SP-404SX/SMPL/SIDECHN.BIN";
const OLD_SIDECHAIN: &str = "/404NEXT/SIDECHN.BIN";
const DRUMS: &str = "/404NEXT/DRUMS.BIN";
const BASS: &str = "/404NEXT/BASS.BIN";
const SOUND: &str = "/ROLAND/SP-404SX/SMPL/A0000001.WAV";
const SLOT: &str = "/BKUP/BKUP1";

fn b(name: &str) -> &'static Button {
    button(name).unwrap()
}

/// A card with a sound on A1 and A2, and the build's files in `/404NEXT`.
fn card(build: &Build) -> Card {
    static CARD: OnceLock<Card> = OnceLock::new();
    let mut card = CARD
        .get_or_init(|| {
            let blank = Card::formatted_on_pc(DEFAULT_SIZE).unwrap();
            let mut card = format_card(&build.update, blank).unwrap();
            let s: Vec<i16> = (0..22_050)
                .map(|i| ((f64::from(i) * 0.0627).sin() * 3000.0) as i16)
                .collect();
            let mut pads = Pads::open(&mut card).unwrap();
            for pad in [1, 2] {
                let sound = Audio::from_samples(44_100, 1, &s);
                pads.import(PadId::new('A', pad).unwrap(), &sound).unwrap();
            }
            card
        })
        .clone();
    build.install(&mut card);
    card
}

fn start(update: &[u8], card: Card) -> Machine {
    let mut m = power_on(update, Some(card), &[]).unwrap();
    m.bus.wsp.set_effects(false);
    wait(&mut m, ms(3200)).unwrap();
    m
}

fn press(m: &mut Machine, names: &[&str]) {
    for n in names {
        tap(m, b(n)).unwrap();
    }
}

fn with_func(m: &mut Machine, name: &str) {
    m.bus.button(b("FUNC"), true);
    wait(m, ms(100)).unwrap();
    press(m, &[name]);
    m.bus.button(b("FUNC"), false);
    wait(m, ms(100)).unwrap();
}

#[track_caller]
fn until(m: &mut Machine, text: &str) {
    for _ in 0..200 {
        if display(m).reads(text) {
            return;
        }
        wait(m, ms(10)).unwrap();
    }
    panic!("{text:?} not shown: {}", display(m));
}

/// Opens a feature of the menu: SdC the sidechain, drU the drums.
#[track_caller]
fn open(m: &mut Machine, feature: &str) {
    with_func(m, "SUB PAD");
    wait(m, ms(500)).unwrap();
    m.bus.knob(0, 300);
    wait(m, ms(200)).unwrap();
    m.bus.knob(0, if feature == "SdC" { 430 } else { 600 });
    until(m, feature);
    wait(m, ms(300)).unwrap(); // the knob comes to rest: on the page it would be a setting
    press(m, &["REC"]);
    wait(m, ms(400)).unwrap();
}

/// Back to the Play page from a feature's first screen, its changes written.
fn close(m: &mut Machine) {
    press(m, &["CANCEL", "CANCEL"]);
    wait(m, ms(1000)).unwrap();
}

/// Backup Save (FUNC + pad 6) or Load (pad 5) with slot 1, up to REC.
fn backup(m: &mut Machine, pad: &str) {
    with_func(m, pad);
    press(m, &["1", "REC"]);
    wait(m, ms(5000)).unwrap();
}
const SAVE: &str = "6";
const LOAD: &str = "5";

fn contents(m: &mut Machine) -> &mut Card {
    &mut m.bus.sdhi.card.as_mut().unwrap().contents
}
fn read(m: &mut Machine, path: &str) -> Option<Vec<u8>> {
    contents(m).read_file(path).ok()
}
/// Whether the backup in slot 1 holds this file: its path is in it, without the first `/` and with each pair of bits
/// swapped.
fn packed(m: &mut Machine, path: &str) -> bool {
    let card = contents(m);
    let swap = |c: u8| (c & 0x55) << 1 | (c & 0xAA) >> 1;
    let name: Vec<u8> = path.bytes().skip(1).map(swap).collect();
    card.list(SLOT).unwrap().iter().any(|(f, _)| {
        let bytes = card.read_file(&format!("{SLOT}/{f}")).unwrap();
        bytes.windows(name.len()).any(|w| w == name)
    })
}

/// The sidechain on, with these keys (0 = pad A1).
fn settings(keys: &[usize]) -> Vec<u8> {
    let mut f = b"SCH1".to_vec();
    f.extend([1, 151, 62, 151, 0, 0, 0, 0]);
    let mut roles = [0u8; 120];
    for k in keys {
        roles[*k] = 1;
    }
    f.extend(roles);
    f
}
/// What the sidechain's page shows: on, and the pads that are keys among the first two.
fn sidechain(m: &mut Machine) -> (bool, [bool; 2]) {
    open(m, "SdC");
    let shown = (display(m).reads("S.on"), [lit(m, b("1")), lit(m, b("2"))]);
    close(m);
    shown
}
/// The drums' pattern: PATTERN SELECT and its pad.
fn choose_pattern(m: &mut Machine, pad: &str) {
    open(m, "drU");
    m.bus.button(b("PATTERN SELECT"), true);
    wait(m, ms(100)).unwrap();
    press(m, &[pad]);
    m.bus.button(b("PATTERN SELECT"), false);
    wait(m, ms(1200)).unwrap();
    close(m);
}
fn shows_pattern(m: &mut Machine, text: &str) -> bool {
    open(m, "drU");
    wait(m, ms(1200)).unwrap();
    let shown = display(m).reads(text);
    close(m);
    shown
}

/// Saved, changed, loaded: the files are back and both features use them without a power cycle.
#[test]
fn a_backup_holds_the_sidechain_and_the_drums() {
    let Some(build) = build() else { return };
    let mut card = card(build);
    card.write_file(SIDECHAIN, &settings(&[1])).unwrap();
    let mut m = start(&build.update, card);
    choose_pattern(&mut m, "3");
    let bank = read(&mut m, DRUMS).expect("the bank is written");
    backup(&mut m, SAVE);
    assert!(packed(&mut m, SIDECHAIN), "no sidechain in the backup");
    assert!(packed(&mut m, DRUMS), "no drums in the backup");

    choose_pattern(&mut m, "5");
    open(&mut m, "SdC");
    press(&mut m, &["1", "REC"]);
    wait(&mut m, ms(1000)).unwrap();
    close(&mut m);
    assert!(read(&mut m, DRUMS).unwrap() != bank);
    assert!(read(&mut m, SIDECHAIN).unwrap() != settings(&[1]));

    backup(&mut m, LOAD);
    assert_eq!(read(&mut m, SIDECHAIN).unwrap(), settings(&[1]));
    assert!(read(&mut m, DRUMS).unwrap() == bank, "the drums' bank");
    assert_eq!(sidechain(&mut m), (true, [false, true]));
    assert!(shows_pattern(&mut m, "P 3"), "the drums play the old bank");
    // Nothing of what they replaced is written back.
    wait(&mut m, ms(2000)).unwrap();
    assert_eq!(read(&mut m, SIDECHAIN).unwrap(), settings(&[1]));
    assert!(read(&mut m, DRUMS).unwrap() == bank);
}

/// CTRL 3 on the drums' bass side: the bass's level, for something to save.
fn bass_level(m: &mut Machine, to: u16) {
    open(m, "drU");
    press(m, &["LO-FI"]);
    for v in [512, to] {
        m.bus.knob(2, v);
        wait(m, ms(300)).unwrap();
    }
    wait(m, ms(1200)).unwrap();
    press(m, &["CANCEL"]); // back to the drums' side
    close(m);
}

/// The bass's lines too, once there are any; loaded, they are what the drums go on with.
#[test]
fn a_backup_holds_the_bass() {
    let Some(build) = build() else { return };
    let mut m = start(&build.update, card(build));
    bass_level(&mut m, 200);
    let bank = read(&mut m, BASS).expect("the lines are written");
    backup(&mut m, SAVE);
    assert!(packed(&mut m, BASS), "no bass in the backup");
    bass_level(&mut m, 900);
    let other = read(&mut m, BASS).unwrap();
    assert!(other != bank);
    backup(&mut m, LOAD);
    wait(&mut m, ms(2000)).unwrap();
    assert!(read(&mut m, BASS).unwrap() == bank);
    bass_level(&mut m, 900);
    // The level alone, near the end of the file, is another: the rest is what was loaded.
    let last = read(&mut m, BASS).unwrap();
    assert!(last[last.len() - 4].abs_diff(other[other.len() - 4]) <= 2);
    assert!(last[..last.len() - 4] == bank[..bank.len() - 4]);
}

/// The extension never opened since power-on: a Save and a Load are as complete.
#[test]
fn a_backup_is_whole_with_the_extension_never_opened() {
    let Some(build) = build() else { return };
    let mut card = card(build);
    card.write_file(SIDECHAIN, &settings(&[1])).unwrap();
    let mut m = start(&build.update, card);
    choose_pattern(&mut m, "3");
    let bank = read(&mut m, DRUMS).unwrap();
    let card = m.bus.sdhi.remove().unwrap();
    let mut m = start(&build.update, card);
    backup(&mut m, SAVE);
    let mut card = m.bus.sdhi.remove().unwrap();
    card.write_file(SIDECHAIN, &settings(&[0])).unwrap();
    card.remove(DRUMS).unwrap();
    let mut m = start(&build.update, card);
    backup(&mut m, LOAD);
    assert_eq!(read(&mut m, SIDECHAIN).unwrap(), settings(&[1]));
    assert!(read(&mut m, DRUMS).unwrap() == bank);
    assert_eq!(sidechain(&mut m), (true, [false, true]));
    assert!(shows_pattern(&mut m, "P 3"));
}

/// A change made just before a Save, too late for the tick to have written it.
#[test]
fn a_change_not_yet_written_is_in_the_backup() {
    let Some(build) = build() else { return };
    let mut m = start(&build.update, card(build));
    open(&mut m, "SdC");
    let quick = |m: &mut Machine, name: &str, down: bool| {
        m.bus.button(b(name), down);
        wait(m, ms(25)).unwrap();
    };
    let written = |m: &mut Machine| read(m, SIDECHAIN).is_some();
    for name in ["2", "CANCEL", "CANCEL"] {
        quick(&mut m, name, true);
        quick(&mut m, name, false);
    }
    quick(&mut m, "FUNC", true);
    quick(&mut m, "6", true);
    quick(&mut m, "6", false);
    quick(&mut m, "FUNC", false);
    quick(&mut m, "1", true);
    quick(&mut m, "1", false);
    assert!(!written(&mut m), "written already: this test shows nothing");
    quick(&mut m, "REC", true);
    quick(&mut m, "REC", false);
    wait(&mut m, ms(5000)).unwrap();
    assert!(packed(&mut m, SIDECHAIN));
    let f = read(&mut m, SIDECHAIN).unwrap();
    assert_eq!((f[4], f[13]), (0, 1), "off, A2 a key");
}

/// A backup made by 1.07: the drums stay as they are, the sidechain goes back to its defaults. Loaded already or not,
/// and wherever its settings were: 1.07's own Load empties the new place only.
fn an_older_backup(place: &str, opened: bool) {
    let Some(build) = build() else { return };
    let stock = root().join("official/sp404sx_sys_v107/sp404sx_up.bin");
    let Ok(stock) = std::fs::read(stock) else {
        eprintln!("skipped: no official/ (see README)");
        return;
    };
    let mut m = start(&stock, card(build));
    backup(&mut m, SAVE);
    let mut card = m.bus.sdhi.remove().unwrap();
    card.write_file(place, &settings(&[1])).unwrap();
    let mut m = start(&build.update, card);
    if opened {
        choose_pattern(&mut m, "3");
        assert_eq!(sidechain(&mut m), (true, [false, true]));
    }
    let bank = read(&mut m, DRUMS);
    backup(&mut m, LOAD);
    assert!(read(&mut m, SOUND).is_some(), "the samples");
    assert_eq!(sidechain(&mut m), (false, [false, false]));
    if opened {
        assert!(shows_pattern(&mut m, "P 3"));
        assert!(read(&mut m, DRUMS) == bank, "the drums' bank");
    }
    let card = m.bus.sdhi.remove().unwrap();
    let mut m = start(&build.update, card);
    assert_eq!(sidechain(&mut m), (false, [false, false]), "next time");
}
#[test]
fn an_older_backup_leaves_the_drums_and_resets_the_sidechain() {
    an_older_backup(SIDECHAIN, true);
}
#[test]
fn an_older_backup_with_the_extension_never_opened() {
    an_older_backup(SIDECHAIN, false);
}
#[test]
fn an_older_backup_and_settings_in_the_old_place() {
    an_older_backup(OLD_SIDECHAIN, false);
}

/// Development builds of 3.10 kept the settings in `/404NEXT`: they move, whole, the first time they are read.
#[test]
fn settings_in_the_old_place_move_to_the_new_one() {
    let Some(build) = build() else { return };
    let mut card = card(build);
    card.write_file(OLD_SIDECHAIN, &settings(&[1])).unwrap();
    let mut m = start(&build.update, card.clone());
    assert_eq!(sidechain(&mut m), (true, [false, true]));
    wait(&mut m, ms(1000)).unwrap();
    assert_eq!(read(&mut m, SIDECHAIN), Some(settings(&[1])));
    assert_eq!(read(&mut m, OLD_SIDECHAIN), None);

    // Both there: the new one counts, and the old one goes.
    card.write_file(SIDECHAIN, &settings(&[0])).unwrap();
    let mut m = start(&build.update, card);
    assert_eq!(sidechain(&mut m), (true, [true, false]));
    wait(&mut m, ms(1000)).unwrap();
    assert_eq!(read(&mut m, SIDECHAIN), Some(settings(&[0])));
    assert_eq!(read(&mut m, OLD_SIDECHAIN), None);
}

/// Without `DRUMS.BIN` a Save is as it was; without `/404NEXT` a Load of a whole backup still brings everything back.
#[test]
fn a_missing_file_or_folder_stops_neither() {
    let Some(build) = build() else { return };
    let mut m = start(&build.update, card(build));
    backup(&mut m, SAVE);
    assert!(packed(&mut m, SOUND), "no backup");
    assert!(!packed(&mut m, DRUMS));

    // A new backup needs an empty slot.
    let mut card = m.bus.sdhi.remove().unwrap();
    for (f, _) in card.list(SLOT).unwrap() {
        card.remove(&format!("{SLOT}/{f}")).unwrap();
    }
    card.remove(SLOT).unwrap();
    let mut m = start(&build.update, card);
    choose_pattern(&mut m, "3");
    let bank = read(&mut m, DRUMS).unwrap();
    backup(&mut m, SAVE);
    assert!(packed(&mut m, DRUMS));
    let mut card = m.bus.sdhi.remove().unwrap();
    for (f, _) in card.list("/404NEXT").unwrap() {
        card.remove(&format!("/404NEXT/{f}")).unwrap();
    }
    card.remove("/404NEXT").unwrap();
    card.remove(SOUND).unwrap();
    let mut m = start(&build.update, card);
    backup(&mut m, LOAD);
    assert!(read(&mut m, SOUND).is_some(), "the sample");
    assert!(read(&mut m, DRUMS).as_ref() == Some(&bank), "the drums");
    assert!(!display(&mut m).reads("Err"), "{}", display(&mut m));
}

/// The drums are packed last: 1.07 itself, which gives up at a file whose folder is missing, has everything else back.
#[test]
fn a_whole_backup_loads_on_1_07_without_the_folder() {
    let Some(build) = build() else { return };
    let stock = root().join("official/sp404sx_sys_v107/sp404sx_up.bin");
    let Ok(stock) = std::fs::read(stock) else {
        eprintln!("skipped: no official/ (see README)");
        return;
    };
    let mut m = start(&build.update, card(build));
    choose_pattern(&mut m, "3");
    backup(&mut m, SAVE);
    assert!(packed(&mut m, DRUMS));
    let mut card = m.bus.sdhi.remove().unwrap();
    let dir = "/ROLAND/SP-404SX/SMPL";
    let mut before = card.list(dir).unwrap();
    for (f, _) in card.list("/404NEXT").unwrap() {
        card.remove(&format!("/404NEXT/{f}")).unwrap();
    }
    card.remove("/404NEXT").unwrap();
    card.remove(SOUND).unwrap();
    let mut m = start(&stock, card);
    backup(&mut m, LOAD);
    let mut after = contents(&mut m).list(dir).unwrap();
    before.sort();
    after.sort();
    assert_eq!(after, before);
}

/// Too little room for the backup: 1.07 refuses it, and nothing on the card is lost.
#[test]
fn a_full_card_refuses_the_save_and_loses_nothing() {
    let Some(build) = build() else { return };
    let mut m = start(&build.update, card(build));
    choose_pattern(&mut m, "3");
    let mut card = m.bus.sdhi.remove().unwrap();
    let free = card.with_fs(|fs| {
        let s = fs.stats()?;
        Ok(s.free_clusters() as usize * s.cluster_size() as usize)
    });
    card.write_file("/FILLER.BIN", &vec![0; free.unwrap() - 700_000])
        .unwrap();
    let before = [SOUND, DRUMS].map(|f| card.read_file(f).unwrap());
    let mut m = start(&build.update, card);
    backup(&mut m, SAVE);
    let slot = contents(&mut m).list(SLOT).unwrap_or_default();
    assert!(slot.is_empty(), "{slot:?}");
    let after = [SOUND, DRUMS].map(|f| read(&mut m, f).unwrap());
    assert!(before == after);
}

/// The drums' bank counts among what has to fit: with room for all the rest and not for it, 1.07 refuses the Save.
#[test]
fn the_drums_count_in_the_room_a_save_needs() {
    let Some(build) = build() else { return };
    let mut m = start(&build.update, card(build));
    choose_pattern(&mut m, "3");
    let mut card = m.bus.sdhi.remove().unwrap();
    // As 1.07 adds it up: 1 MB, and each file with 262 bytes more.
    let mut needs = 1 << 20;
    for dir in ["SMPL", "PTN"] {
        for (_, size) in card.list(&format!("/ROLAND/SP-404SX/{dir}")).unwrap() {
            needs += size.map_or(0, |s| s as usize + 262);
        }
    }
    let bank = card.read_file(DRUMS).unwrap().len();
    // Free space comes in clusters: one more file on the list, of the size that puts the limit halfway through the bank.
    const CLUSTER: usize = 32 << 10;
    let short = needs + 262 + bank / 2;
    let more = CLUSTER - short % CLUSTER;
    card.write_file("/ROLAND/SP-404SX/SMPL/J0000012.WAV", &vec![0; more])
        .unwrap();
    let free = card.with_fs(|fs| {
        let s = fs.stats()?;
        assert_eq!(s.cluster_size() as usize, CLUSTER);
        Ok(s.free_clusters() as usize * CLUSTER)
    });
    let filler = vec![0; free.unwrap() - (short + more)];
    card.write_file("/FILLER.BIN", &filler).unwrap();
    let mut without = card.clone();
    without.write_file("/FILLER2.BIN", &vec![0; bank]).unwrap();
    without.remove(DRUMS).unwrap();
    for (card, fits) in [(card, false), (without, true)] {
        let mut m = start(&build.update, card);
        backup(&mut m, SAVE);
        let saved = contents(&mut m).list(SLOT).unwrap_or_default();
        assert_eq!(!saved.is_empty(), fits, "{saved:?}");
    }
}
