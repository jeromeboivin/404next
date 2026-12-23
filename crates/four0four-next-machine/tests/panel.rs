//! The panel on Roland's 1.07 file (E7): the display at power-on, the power-on combinations,
//! the bank and pad LEDs and the import message. Skipped when `official/` does not hold the
//! stock file; the release check also needs python3, to run the fork's patcher.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use four0four_next_machine::Machine;
use four0four_next_machine::card::{Card, DEFAULT_SIZE};
use four0four_next_machine::clock::ms;
use four0four_next_machine::operate::{display, format_card, lit, power_on, tap, wait, watch};
use four0four_next_machine::panel::{Button, Display, button};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn stock() -> Option<Vec<u8>> {
    let path = root().join("official/sp404sx_sys_v107/sp404sx_up.bin");
    let file = std::fs::read(&path);
    if file.is_err() {
        eprintln!("skipped: {} not found (see README)", path.display());
    }
    file.ok()
}

/// A 4 GB card formatted by 1.07 itself, made once for all the tests.
fn sp404_card(stock: &[u8]) -> Card {
    static CARD: OnceLock<Card> = OnceLock::new();
    CARD.get_or_init(|| format_card(stock, Card::formatted_on_pc(DEFAULT_SIZE).unwrap()).unwrap())
        .clone()
}

fn b(name: &str) -> &'static Button {
    button(name).unwrap()
}

/// 1.07 on the Play page, 3.2 s after power-on, with an SP-404-formatted card.
fn play_page(stock: &[u8]) -> Machine {
    let mut m = power_on(stock, Some(sp404_card(stock)), &[]).unwrap();
    wait(&mut m, ms(3200)).unwrap();
    m
}

fn shows(seen: &[Display], text: &str) -> bool {
    seen.iter().any(|d| d.reads(text))
}

fn texts(seen: &[Display]) -> Vec<String> {
    seen.iter().map(ToString::to_string).collect()
}

#[test]
fn power_on_shows_dashes_on_the_play_page() {
    let Some(stock) = stock() else { return };
    let mut m = power_on(&stock, Some(sp404_card(&stock)), &[]).unwrap();
    let seen = watch(&mut m, ms(3500)).unwrap();
    assert!(display(&mut m).reads("---"), "{:?}", texts(&seen));
    // The name scrolls past first.
    assert!(shows(&seen, "-40"), "{:?}", texts(&seen));
}

#[test]
fn mark_at_power_on_shows_the_version() {
    let Some(stock) = stock() else { return };
    let mut m = power_on(&stock, Some(sp404_card(&stock)), &[b("MARK")]).unwrap();
    let seen = watch(&mut m, ms(4000)).unwrap();
    assert!(shows(&seen, "1.07"), "{:?}", texts(&seen));
}

#[test]
fn mark_at_power_on_shows_3_10_on_the_release() {
    let Some(stock) = stock() else { return };
    let dir = std::env::temp_dir().join(format!("sp404-panel-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("sp404sx_up.bin");
    let run = Command::new("python3")
        .arg("-I")
        .arg(root().join("firmware/patch.py"))
        .arg(root().join("official/sp404sx_sys_v107/sp404sx_up.bin"))
        .arg("-o")
        .arg(&out)
        .output();
    let build = match run {
        Ok(o) if o.status.success() => std::fs::read(&out).unwrap(),
        Ok(o) => panic!("patch.py failed: {}", String::from_utf8_lossy(&o.stderr)),
        Err(e) => {
            eprintln!("skipped: python3 not available ({e})");
            return;
        }
    };
    std::fs::remove_dir_all(&dir).ok();
    let mut m = power_on(&build, Some(sp404_card(&stock)), &[b("MARK")]).unwrap();
    let seen = watch(&mut m, ms(4000)).unwrap();
    assert!(shows(&seen, "3.10"), "{:?}", texts(&seen));
}

#[test]
fn cancel_at_power_on_turns_protection_off() {
    let Some(stock) = stock() else { return };
    let mut m = power_on(&stock, Some(sp404_card(&stock)), &[b("CANCEL")]).unwrap();
    let seen = watch(&mut m, ms(4000)).unwrap();
    assert!(shows(&seen, "P.oF"), "{:?}", texts(&seen));
}

#[test]
fn bank_buttons_light_the_current_bank() {
    let Some(stock) = stock() else { return };
    let mut m = play_page(&stock);
    let banks = ["BANK A/F", "BANK B/G", "BANK C/H", "BANK D/I", "BANK E/J"].map(b);
    let lit_banks = |m: &mut Machine| banks.iter().map(|&x| lit(m, x)).collect::<Vec<_>>();
    assert_eq!(lit_banks(&mut m), [true, false, false, false, false]);
    tap(&mut m, banks[2]).unwrap();
    assert_eq!(lit_banks(&mut m), [false, false, true, false, false]);
}

#[test]
fn rec_blinks_the_pads_ready_to_sample() {
    let Some(stock) = stock() else { return };
    let mut m = play_page(&stock);
    let pads: Vec<_> = (1..=12).map(|i| b(&i.to_string())).collect();
    assert!(pads.iter().all(|&p| !lit(&mut m, p)));
    tap(&mut m, b("REC")).unwrap();
    assert!(lit(&mut m, b("REC")));
    assert!(pads.iter().all(|&p| lit(&mut m, p)));
    tap(&mut m, b("CANCEL")).unwrap();
    assert!(!lit(&mut m, b("REC")));
}

#[test]
fn sub_pad_lights_while_held_and_ext_source_toggles() {
    let Some(stock) = stock() else { return };
    let mut m = play_page(&stock);
    m.bus.button(b("SUB PAD"), true);
    wait(&mut m, ms(100)).unwrap();
    assert!(lit(&mut m, b("SUB PAD")));
    m.bus.button(b("SUB PAD"), false);
    wait(&mut m, ms(100)).unwrap();
    assert!(!lit(&mut m, b("SUB PAD")));
    tap(&mut m, b("EXT SOURCE")).unwrap();
    assert!(lit(&mut m, b("EXT SOURCE")));
    tap(&mut m, b("EXT SOURCE")).unwrap();
    assert!(!lit(&mut m, b("EXT SOURCE")));
}

/// The most red and blue the illumination shows over `t`.
fn brightest(m: &mut Machine, t: u64) -> [u8; 2] {
    let mut most = [0u8; 2];
    for _ in 0..t / ms(10) {
        wait(m, ms(10)).unwrap();
        let now = m.bus.iic3.illumination.levels();
        most = [most[0].max(now[0]), most[1].max(now[1])];
    }
    most
}

/// FUNC + pad 7 sets the illumination with CTRL 3, and shows it while the knob turns.
#[test]
fn illumination_setting_picks_the_colours() {
    let Some(stock) = stock() else { return };
    let mut m = play_page(&stock);
    m.bus.button(b("FUNC"), true);
    wait(&mut m, ms(100)).unwrap();
    tap(&mut m, b("7")).unwrap();
    m.bus.button(b("FUNC"), false);
    for (knob, text, colours) in [
        (0, "oFF", [false, false]),
        (800, " r ", [true, false]),
        (600, " b ", [false, true]),
        (256, "r b", [true, true]),
    ] {
        m.bus.knob(2, knob);
        // Longer than a fade, so the colour before has gone.
        wait(&mut m, ms(2500)).unwrap();
        assert!(display(&mut m).reads(text), "{text}: {}", display(&mut m));
        // A full cycle of the two colours at the card's default tempo.
        let most = brightest(&mut m, ms(5000));
        assert_eq!(most.map(|v| v > 200), colours, "{text}: {most:?}");
        assert!(
            most.iter().zip(colours).all(|(&v, on)| on || v == 0),
            "{text}: {most:?}"
        );
    }
}

/// FUNC + pad 3 imports from /ROLAND/IMPORT; with nothing there, 1.07 says `EMP`.
#[test]
fn import_with_an_empty_folder_shows_emp() {
    let Some(stock) = stock() else { return };
    let mut m = play_page(&stock);
    m.bus.button(b("FUNC"), true);
    wait(&mut m, ms(100)).unwrap();
    tap(&mut m, b("3")).unwrap();
    m.bus.button(b("FUNC"), false);
    let seen = watch(&mut m, ms(1500)).unwrap();
    assert!(shows(&seen, "EMP"), "{:?}", texts(&seen));
}

/// A card only a PC formatted lacks the SP-404's files: 1.07 refuses it with `EJC`.
#[test]
fn import_from_a_pc_formatted_card_shows_ejc() {
    let Some(stock) = stock() else { return };
    let mut m = power_on(&stock, Some(Card::formatted(DEFAULT_SIZE).unwrap()), &[]).unwrap();
    wait(&mut m, ms(3200)).unwrap();
    m.bus.button(b("FUNC"), true);
    wait(&mut m, ms(100)).unwrap();
    tap(&mut m, b("3")).unwrap();
    m.bus.button(b("FUNC"), false);
    let seen = watch(&mut m, ms(1500)).unwrap();
    assert!(shows(&seen, "EJC"), "{:?}", texts(&seen));
}
