//! Using the emulated SP-404 the way its owner would, through the panel: pressing buttons, and
//! jobs built from them, such as formatting a card.
//!
//! A card that 1.07 will work with has to be formatted by an SP-404: besides the mark in the MBR
//! (`card.rs`), the SP-404's formatter writes Roland's folders and its pad data files, and without
//! them every card action shows `EJC`. Rather than imitate those files, [`format_card`] has the
//! firmware itself format the card.

use crate::card::Card;
use crate::clock::ms;
use crate::machine::{Machine, Options, Stop};
use crate::panel::{Button, Display, button};

/// Runs `m` for `t` Iφ cycles of machine time; an error if it stops on the way.
pub fn wait(m: &mut Machine, t: u64) -> Result<(), String> {
    let end = m.bus.now + t;
    while m.bus.now < end {
        let until = m.timeline.as_ref().map_or(end, |t| t.next().min(end));
        match m.run(until.saturating_sub(m.bus.now).max(1), &[]) {
            Stop::Limit => {}
            stop => return Err(format!("{stop} at {:08X}", m.cpu.pc)),
        }
        if let Some(t) = &mut m.timeline
            && m.bus.now >= t.next()
        {
            let bus = &mut m.bus;
            t.look(bus.now, &mut bus.ports.panel, &bus.adc.inputs, &mut bus.wsp);
        }
    }
    Ok(())
}

/// Presses `b` for 100 ms, then releases it and waits 100 ms: long enough for the key scan,
/// which debounces over two 1 ms passes, to see both.
pub fn tap(m: &mut Machine, b: &Button) -> Result<(), String> {
    m.bus.button(b, true);
    wait(m, ms(100))?;
    m.bus.button(b, false);
    wait(m, ms(100))
}

/// Switches on an SP-404 running `build` with `card` in the slot and `held` buttons down, as
/// for the power-on combinations; they stay down until released.
pub fn power_on(build: &[u8], card: Option<Card>, held: &[&Button]) -> Result<Machine, String> {
    let mut m = Machine::direct_boot(build, &Options::default()).map_err(|e| e.to_string())?;
    if let Some(card) = card {
        m.bus.sdhi.insert(card);
    }
    for b in held {
        m.bus.button(b, true);
    }
    Ok(m)
}

/// What the display shows now.
pub fn display(m: &mut Machine) -> Display {
    m.bus.ports.panel.display(m.bus.now)
}

/// Whether `b`'s LED is lit (or blinking) now.
pub fn lit(m: &mut Machine, b: &Button) -> bool {
    b.light
        .is_some_and(|l| m.bus.ports.panel.light(m.bus.now, l) > 0.2)
}

/// Runs `m` for `t` Iφ cycles and returns each display it showed, in order, every 10 ms.
pub fn watch(m: &mut Machine, t: u64) -> Result<Vec<Display>, String> {
    let mut seen: Vec<Display> = Vec::new();
    let end = m.bus.now + t;
    while m.bus.now < end {
        wait(m, ms(10))?;
        let d = display(m);
        if seen.last() != Some(&d) {
            seen.push(d);
        }
    }
    Ok(seen)
}

fn named(name: &str) -> &'static Button {
    button(name).unwrap_or_else(|| panic!("no button {name}"))
}

/// Runs the stock import (FUNC + pad 3) and puts the first file of /ROLAND/IMPORT on `pad` of
/// the current bank, confirming with REC. Returns a second after the file has left the IMPORT
/// folder, with the Play page back.
pub fn stock_import(m: &mut Machine, pad: &Button) -> Result<(), String> {
    let func = named("FUNC");
    m.bus.button(func, true);
    wait(m, ms(100))?;
    tap(m, named("3"))?;
    m.bus.button(func, false);
    wait(m, ms(100))?;
    tap(m, pad)?;
    tap(m, named("REC"))?;
    for _ in 0..100 {
        wait(m, ms(100))?;
        let left = m.bus.sdhi.card.as_mut().is_some_and(|c| {
            c.contents
                .list("/ROLAND/IMPORT")
                .is_ok_and(|files| files.is_empty())
        });
        if left {
            // 1.07 shows the pad's tempo about half a second later.
            return wait(m, ms(1000));
        }
    }
    Err(format!(
        "the import did not finish (the display shows {})",
        display(m)
    ))
}

/// Formats `card` on the SP-404 running `build`, as its owner does: with the card in the slot,
/// a bank button opens the format page (1.07 opens it for a card it cannot use), a second press
/// asks for confirmation (DEL blinks) and DEL formats. Returns the card once the firmware is
/// back on the Play page.
pub fn format_card(build: &[u8], card: Card) -> Result<Card, String> {
    let mut m = power_on(build, Some(card), &[])?;
    wait(&mut m, ms(3200))?;
    let bank = named("BANK A/F");
    tap(&mut m, bank)?;
    tap(&mut m, bank)?;
    tap(&mut m, named("DEL"))?;
    // Formatting a 4 GB card takes 1.07 about 0.3 s; allow far more.
    for _ in 0..100 {
        wait(&mut m, ms(100))?;
        let formatted = m.bus.sdhi.card.as_mut().is_some_and(|c| {
            c.contents
                .read_file("/ROLAND/SP-404SX/SMPL/PAD_INFO.BIN")
                .is_ok()
        });
        if formatted && display(&mut m).reads("---") {
            return m.bus.sdhi.remove().ok_or_else(|| "the card is gone".into());
        }
    }
    Err(format!(
        "the card was not formatted (the display shows {})",
        display(&mut m)
    ))
}
