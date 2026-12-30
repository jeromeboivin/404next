//! `four0four-next-emu`: runs SP-404SX/A update files. Emulator commands arrive with milestone steps E4 to E10.

mod audio_out;
mod debugger;
mod midi_port;
mod panel_art;
mod panel_view;
mod play;
mod settings;
mod settings_window;
mod shot;
mod wsp_run;

use std::path::Path;
use std::process::ExitCode;

use four0four_next_image::{UpdateFile, repack};
use four0four_next_machine::card::{self, Card};
use four0four_next_machine::clock::ms;
use four0four_next_machine::script::Script;
use four0four_next_machine::wav;
use four0four_next_machine::{Machine, Options, Stop, Symbols, UnknownAccess, report};
use four0four_next_machine::{midi, wsp};
use four0four_next_pads::{Folder, PadId, Pads};

/// The symbols shipped for 1.07, used unless `--symbols` replaces them.
const SYMBOLS: &str = include_str!("../../../symbols/1.07.sym");

const USAGE: &str = "usage:
  four0four-next-emu run <update-file> [options]
      Direct boot, then run until something stops the machine; print a report.
      --limit <n>        stop after n instructions (default 100000000)
      --until <addr|sym> stop when the PC reaches this address or symbol (repeatable)
      --watch <addr|sym> stop when a data write touches this address (repeatable)
      --latch            log unknown accesses and carry on, instead of stopping at the first
      --trace <file>     write one line per instruction (large: about 100 bytes each)
      --from <addr|sym>  run to this address or symbol first; the trace, --until and --watch
                         start there
      --symbols <file>   add or override symbols (default: symbols/1.07.sym)
      --card <dir|image|blank>
                         put an SD card in the slot at power-on: a card formatted as the SP-404
                         formats it, holding a copy of a folder (such as a copy of a real card,
                         or a folder with sp404sx_up.bin to update), a raw card image, or empty
      --card-size <MB>   size of a card made from a folder or blank (default 4096; up to 2048 is
                         a standard-capacity card with FAT16, above that SDHC with FAT32)
      --card-out <file>  write the card as a raw image when the run stops
      --pad <A1=file>    put a WAV or AIFF file on a pad of the card before power-on, as a
                         computer would (repeatable; the card must be one the SP-404 formatted)
      --midi <file.mid>  play a Standard MIDI File into MIDI IN
      --midi-at <ms>     machine time at which the file starts (default 3500: the Play page is up)
      --line-in <file.wav>
                         play a 44.1 kHz WAV file into the line input (what sampling records)
      --line-in-at <ms>  machine time at which it starts (default 3500)
      --audio-out <file.wav>
                         write what the SP-404 plays as a 16-bit stereo WAV file
      --no-effects       bypass every effect; by default 1.07's mixer and the effect that is on
                         run on the WSP core model
  four0four-next-emu gate <update-file> [--stock <file>] [--scripts <dir>]
      The flash gate: boots the build with a card without an update file (to the update check,
      then the Play page), then with Roland's file on the card (the update must flash it), then
      power-cycles into the flashed firmware; runs every scripted session meanwhile. Prints pass
      or FAIL for each check, with the reason. Exit status 0 only if every check passes.
      --stock <file>     Roland's 1.07 file (default: official/sp404sx_sys_v107/sp404sx_up.bin)
      --scripts <dir>    the sessions to run: every .toml file in it (default: tests/scripts);
                         give it again for more folders, as firmware/tests/scripts for the fork
  four0four-next-emu script <update-file> [--shots <dir>] [--record <dir>] <script.toml>...
      Runs scripted panel sessions (format: tests/scripts/README.md) on the build and prints
      pass or FAIL for each, with the reason. Exit status 0 only if all pass. With --shots, each
      `screenshot` step saves a PNG of the panel into <dir>. With --record, each script leaves
      <its name>.json, the panel's lights, display, buttons and knobs against machine time, and
      <its name>.wav, what the SP-404 played, in <dir>.
  four0four-next-emu play <update-file> [--card <dir|image|blank>] [--card-size <MB>] [--card-out <file>]
                [--put <dir>] [--pad <A1=file>]... [--midi <file.mid>] [--midi-at <ms>] [--line-in <file.wav>]
                [--line-in-at <ms>] [--audio-out <file.wav>] [--no-effects]
      The SP-404A to play with: its panel as drawn from the real unit, running at once, with sound.
      Click or drag the controls, right-click a button to keep it held; keys as in debug. POWER
      on the back panel switches off and on, keeping the flash and the card; the SD slot pulls
      the card out or puts it back. Settings, at the bottom, chooses the computer's audio output
      and the MIDI port that plays into MIDI IN, and keeps them. With the card out, drop WAV or
      AIFF files on a pad to put them there (several fill the pads from that one on); put the
      card back and switch off and on to play them. Without --card, the build formats a new card
      first (about 3 s); --card-out writes the card when the window closes, and --card <image>
      takes it back next time. --put copies what is in a folder onto the card first, as a
      computer would (folders there are kept, files of the same name replaced).
  four0four-next-emu debug <update-file> [--latch] [--symbols <file>] [--card <dir|image|blank>]
                 [--pad <A1=file>]... [--midi <file.mid>] [--midi-at <ms>] [--line-in <file.wav>]
                 [--line-in-at <ms>] [--audio-out <file.wav>] [--no-effects]
      Direct boot in the debugger window (registers, disassembly, breakpoints, memory, trace,
      unknown-access log, panel, MIDI IN from a host port, audio out to the host). F5 runs or
      pauses, F10 steps. The MIDI file and the line input start again at each reset;
      --audio-out records from the start until the window closes.
  four0four-next-emu wsp-run <update-file> [options]
      Boots to the Play page, switches FX 1 on and sets the knobs, then runs core 1's effect
      program on the WSP model (not the unit's chip: the fields the probe hasn't measured are
      guesses, and counted). Prints the guesses met and each recorded word's peak.
      --fx <n|off>       the effect button to press (default 1)
      --knobs <a,b,c>    CTRL 1, 2, 3 positions, 0-1023 (default 512,512,512)
      --signal <s>       impulse, silence, sine:<Hz>, sweep:<from>:<to> (log, over the run), or
                         wav:<file> (left channel, 44.1 kHz) (default impulse)
      --level <x>        the signal's peak, 0 to 1 (default 0.5)
      --samples <n>      samples to run (default 44100)
      --warmup <n>       samples of silence run first, while the effect fades in (default 44100)
      --in <a,b,...>     data words the signal is written to before each sample (default 0x205,0x207)
      --tap <a,b,...>    data words recorded after each sample, one channel each (default
                         0x214,0x216,0x224,0x226)
      --out <file.wav>   write the recorded words as a 16-bit WAV file, one channel per word
      --changed          also list every data word that ever differs from a run with silence,
                         with the first sample it does and the peak difference
      --trace <from>-<to> print the registers after each of these steps in the first sample
      --raw <file>       write the recorded words as 32-bit little-endian integers, one per word
                         and sample, interleaved
      --delay-distance <n> set the delay memory's read taps <n> samples behind the writes, as the
                         firmware does when TIME changes (FX 3; the echo comes n + 4 samples later).
                         The firmware uses TIME's note at the tempo, in samples, capped at 88200, minus
                         2; booted on a fresh card it has no tempo, so it uses the cap
  four0four-next-emu pads <card> list [bank]
  four0four-next-emu pads <card> import <pad> <file> [<pad> <file>]...
  four0four-next-emu pads <card> export <pad> <file.wav>
  four0four-next-emu pads <card> delete <pad>...
  four0four-next-emu pads <card> clear [bank]
      The pads of a card the SP-404 formatted: a mounted card or a copy of one (a folder), or a
      card image (changed in place). import puts WAV or AIFF files on pads as the SP-404 holds
      them (up to 44.1 kHz, mono or stereo; 16-bit, or 8-bit kept); export writes a pad's sample
      as a plain WAV; clear empties a bank, or every pad. Back up a real card first.
  four0four-next-emu image info <update-file>
  four0four-next-emu image unpack <update-file> <image-out>
  four0four-next-emu image repack <original-update-file> <new-image> <update-file-out>

Keep Roland's file and everything made from it (images, repacked files) in official/ or outside the repo.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["run", file, opts @ ..] => run(file, opts),
        ["play", file, opts @ ..] => play(file, opts),
        ["debug", file, opts @ ..] => debug(file, opts),
        ["gate", file, opts @ ..] => gate(file, opts),
        ["script", file, opts @ ..] => script(file, opts),
        ["wsp-run", file, opts @ ..] => wsp_run::wsp_run(file, opts),
        ["pads", card, cmd @ ..] => pads_cmd(card, cmd),
        ["image", "info", file] => info(file),
        ["image", "unpack", file, out] => unpack(file, out),
        ["image", "repack", original, image, out] => repack_cmd(original, image, out),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn read(path: &str) -> Result<Vec<u8>> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}").into())
}

fn write(path: &str, bytes: &[u8]) -> Result<()> {
    std::fs::write(Path::new(path), bytes).map_err(|e| format!("{path}: {e}").into())
}

fn parse(path: &str) -> Result<UpdateFile> {
    UpdateFile::parse(&read(path)?).map_err(|e| format!("{path}: {e}").into())
}

fn info(path: &str) -> Result<()> {
    let f = parse(path)?;
    println!("tag       {}", f.tag);
    println!("version   {}", f.tag.version().unwrap_or("?"));
    println!("image     {:#x} bytes", f.image.len());
    println!("stream    {} bytes", f.stream_len);
    println!("checksum  {:#06x} (ok)", f.checksum);
    Ok(())
}

fn unpack(path: &str, out: &str) -> Result<()> {
    let f = parse(path)?;
    write(out, &f.image)?;
    println!("{out}: {:#x} bytes, load at 0x0C080000", f.image.len());
    Ok(())
}

fn repack_cmd(original: &str, image: &str, out: &str) -> Result<()> {
    let r = repack(&read(original)?, &read(image)?).map_err(|e| format!("{original}: {e}"))?;
    let check = UpdateFile::parse(&r.file)?;
    if check.image != read(image)? {
        return Err(
            "internal error: the repacked file does not decode to the image (nothing written)"
                .into(),
        );
    }
    write(out, &r.file)?;
    println!(
        "{out}: {} bytes, {} references rewritten as literals",
        r.file.len(),
        r.rewritten
    );
    Ok(())
}

struct RunArgs {
    limit: u64,
    until: Vec<String>,
    watch: Vec<String>,
    latch: bool,
    trace: Option<String>,
    from: Option<String>,
    symbols: Option<String>,
    card: Option<String>,
    card_size: u64,
    card_out: Option<String>,
    /// A folder whose files go onto the card.
    put: Option<String>,
    pads: Vec<(String, String)>,
    midi: Option<String>,
    midi_at: u64,
    line_in: Option<String>,
    line_in_at: u64,
    audio_out: Option<String>,
    no_effects: bool,
}

fn run_args(opts: &[&str]) -> Result<RunArgs> {
    let mut a = RunArgs {
        limit: 100_000_000,
        until: vec![],
        watch: vec![],
        latch: false,
        trace: None,
        from: None,
        symbols: None,
        card: None,
        card_size: card::DEFAULT_SIZE,
        card_out: None,
        put: None,
        pads: vec![],
        midi: None,
        midi_at: 3500,
        line_in: None,
        line_in_at: 3500,
        audio_out: None,
        no_effects: false,
    };
    let mut it = opts.iter();
    while let Some(o) = it.next() {
        let mut value = || {
            it.next()
                .map(|v| v.to_string())
                .ok_or(format!("{o} needs a value"))
        };
        match *o {
            "--limit" => {
                a.limit = value()?
                    .replace('_', "")
                    .parse()
                    .map_err(|_| "bad --limit")?
            }
            "--until" => a.until.push(value()?),
            "--watch" => a.watch.push(value()?),
            "--latch" => a.latch = true,
            "--trace" => a.trace = Some(value()?),
            "--from" => a.from = Some(value()?),
            "--symbols" => a.symbols = Some(value()?),
            "--card" => a.card = Some(value()?),
            "--card-size" => {
                let mb: u64 = value()?.parse().map_err(|_| "bad --card-size")?;
                a.card_size = mb << 20;
            }
            "--card-out" => a.card_out = Some(value()?),
            "--put" => a.put = Some(value()?),
            "--pad" => {
                let v = value()?;
                let (pad, file) = v
                    .split_once('=')
                    .ok_or("--pad takes <pad>=<file>, as A1=kick.wav")?;
                a.pads.push((pad.to_string(), file.to_string()));
            }
            "--midi" => a.midi = Some(value()?),
            "--midi-at" => a.midi_at = value()?.parse().map_err(|_| "bad --midi-at")?,
            "--line-in" => a.line_in = Some(value()?),
            "--line-in-at" => a.line_in_at = value()?.parse().map_err(|_| "bad --line-in-at")?,
            "--audio-out" => a.audio_out = Some(value()?),
            "--no-effects" => a.no_effects = true,
            other => return Err(format!("unknown option {other}\n\n{USAGE}").into()),
        }
    }
    Ok(a)
}

fn symbols(extra: Option<&str>) -> Result<Symbols> {
    let mut s = Symbols::parse(SYMBOLS).map_err(|e| format!("symbols/1.07.sym: {e}"))?;
    if let Some(path) = extra {
        let text = String::from_utf8(read(path)?).map_err(|_| format!("{path}: not UTF-8"))?;
        s.add(&text).map_err(|e| format!("{path}: {e}"))?;
    }
    Ok(s)
}

/// A card from `--card`: `blank`, a folder to copy, or a raw image.
fn make_card(spec: &str, size: u64) -> Result<Card> {
    let card = if spec == "blank" {
        Card::formatted(size)
    } else if Path::new(spec).is_dir() {
        Card::from_dir(Path::new(spec), size)
    } else {
        let mut f = std::fs::File::open(spec).map_err(|e| format!("{spec}: {e}"))?;
        return Ok(Card::read_image(&mut f).map_err(|e| format!("{spec}: {e}"))?);
    };
    card.map_err(|e| format!("{spec}: {e}").into())
}

/// Puts what `--put` and `--pad` give onto the card.
fn put_files(card: &mut Card, args: &RunArgs) -> Result<()> {
    if let Some(dir) = &args.put {
        card.put_dir(Path::new(dir))
            .map_err(|e| format!("{dir}: {e}"))?;
    }
    put_pads(card, &args.pads)
}

/// Puts `--pad` files on the card's pads.
fn put_pads(card: &mut Card, pads: &[(String, String)]) -> Result<()> {
    if pads.is_empty() {
        return Ok(());
    }
    let mut p = Pads::open(card).map_err(|e| format!("--pad: {e}"))?;
    for (pad, file) in pads {
        let id: PadId = pad.parse()?;
        p.import_file_bytes(id, &read(file)?)
            .map_err(|e| format!("{file}: {e}"))?;
    }
    Ok(())
}

/// `pads <card> …`: the pads of a folder (a mounted card or a copy) or of a card image.
fn pads_cmd(card: &str, cmd: &[&str]) -> Result<()> {
    if Path::new(card).is_dir() {
        pads_on(Folder::new(card), cmd)
    } else {
        let mut image = make_card(card, card::DEFAULT_SIZE)?;
        pads_on(&mut image, cmd)?;
        if !matches!(cmd.first(), Some(&"list") | Some(&"export")) {
            let f = std::fs::File::create(card).map_err(|e| format!("{card}: {e}"))?;
            image
                .write_image_file(f)
                .map_err(|e| format!("{card}: {e}"))?;
        }
        Ok(())
    }
}

fn pads_on<S: four0four_next_pads::Storage>(storage: S, cmd: &[&str]) -> Result<()> {
    let mut pads = Pads::open(storage)?;
    match cmd {
        ["list", bank @ ..] if bank.len() <= 1 => {
            let bank = bank.first().and_then(|b| b.chars().next());
            for p in pads.pads() {
                if bank.is_some_and(|b| !b.eq_ignore_ascii_case(&p.id.bank)) || p.file.is_none() {
                    continue;
                }
                let bytes = u64::from(p.end.saturating_sub(p.start));
                let frames = bytes / (2 * u64::from(p.channels.max(1)));
                println!(
                    "{:<4} {:<14} {} {:>8} frames ({:.2} s at 16-bit)  level {}{}{}{}",
                    p.id.to_string(),
                    p.file.unwrap_or_default(),
                    if p.channels == 2 { "stereo" } else { "mono  " },
                    frames,
                    frames as f64 / 44_100.0,
                    p.settings.level,
                    if p.settings.gate != 0 { ", gate" } else { "" },
                    if p.settings.loop_mode != 0 {
                        ", loop"
                    } else {
                        ""
                    },
                    if p.settings.reverse != 0 {
                        ", reverse"
                    } else {
                        ""
                    },
                );
            }
        }
        ["import", rest @ ..] if !rest.is_empty() && rest.len() % 2 == 0 => {
            for pair in rest.chunks(2) {
                let id: PadId = pair[0].parse()?;
                pads.import_file_bytes(id, &read(pair[1])?)
                    .map_err(|e| format!("{}: {e}", pair[1]))?;
                println!("{id}: {}", pair[1]);
            }
        }
        ["export", pad, out] => {
            let a = pads.sample(pad.parse()?)?;
            let bytes = match a.bits {
                8 => wav::write_bits(a.rate, a.channels, 8, &a.samples()),
                _ => wav::write(a.rate, a.channels, &a.samples()),
            };
            write(out, &bytes)?;
            println!("{out}: {} frames", a.frames());
        }
        ["delete", list @ ..] if !list.is_empty() => {
            for pad in list {
                pads.delete(pad.parse()?)?;
            }
        }
        ["clear", bank @ ..] if bank.len() <= 1 => {
            let n = pads.clear(bank.first().and_then(|b| b.chars().next()))?;
            println!("{n} pads emptied");
        }
        _ => return Err(format!("pads: unknown command\n\n{USAGE}").into()),
    }
    Ok(())
}

/// The events of `--midi`, if given.
fn midi_file(args: &RunArgs) -> Result<Option<Vec<midi::Event>>> {
    let Some(path) = &args.midi else {
        return Ok(None);
    };
    let events = midi::read_file(&read(path)?).map_err(|e| format!("{path}: {e}"))?;
    Ok(Some(events))
}

/// The frames of `--line-in`, if given: a WAV file at the WSP's rate.
fn line_in(args: &RunArgs) -> Result<Option<Vec<[i16; 2]>>> {
    let Some(path) = &args.line_in else {
        return Ok(None);
    };
    let sound = wav::read(&read(path)?).map_err(|e| format!("{path}: {e}"))?;
    if sound.rate != wsp::RATE_1_07 {
        return Err(format!(
            "{path}: {} Hz; the line input runs at {} Hz (resample the file first)",
            sound.rate,
            wsp::RATE_1_07
        )
        .into());
    }
    Ok(Some(sound.frames))
}

/// Writes `frames`, played at the WSP's rate, as a WAV file.
fn write_audio(path: &str, frames: &[[i16; 2]]) -> Result<()> {
    write(path, &wav::write_frames(wsp::RATE_1_07, frames))
}

/// Runs until `limit` instructions in all, or something else stops the machine, collecting what
/// the WSP plays as it goes.
fn run_collecting(m: &mut Machine, limit: u64, until: &[u32], audio: &mut Vec<[i16; 2]>) -> Stop {
    loop {
        let left = limit.saturating_sub(m.cpu.instructions);
        let stop = m.run(left.min(50_000_000), until);
        audio.extend(m.bus.wsp.take_output());
        match stop {
            Stop::Limit if m.cpu.instructions < limit => continue,
            stop => return stop,
        }
    }
}

fn address(text: &str, symbols: &Symbols) -> Result<u32> {
    symbols
        .get(text)
        .or_else(|| u32::from_str_radix(text.trim_start_matches("0x"), 16).ok())
        .ok_or_else(|| format!("{text}: not an address or a known symbol").into())
}

fn run(path: &str, opts: &[&str]) -> Result<()> {
    let args = run_args(opts)?;
    let symbols = symbols(args.symbols.as_deref())?;
    let until = args
        .until
        .iter()
        .map(|u| address(u, &symbols))
        .collect::<Result<Vec<_>>>()?;
    let options = Options {
        unknown: if args.latch {
            UnknownAccess::Latch
        } else {
            UnknownAccess::Stop
        },
    };
    let mut m = Machine::direct_boot(&read(path)?, &options).map_err(|e| format!("{path}: {e}"))?;
    m.bus.wsp.set_effects(!args.no_effects);
    if let Some(spec) = &args.card {
        let mut card = make_card(spec, args.card_size)?;
        put_files(&mut card, &args)?;
        m.bus.sdhi.insert(card);
    } else if !args.pads.is_empty() {
        return Err("--pad needs --card".into());
    }
    if let Some(events) = midi_file(&args)? {
        midi::schedule(&mut m.bus, &events, ms(args.midi_at));
    }
    if let Some(frames) = line_in(&args)? {
        m.bus.wsp.line_in_at(ms(args.line_in_at), frames);
    }
    let mut audio = Vec::new();
    m.watch = args
        .watch
        .iter()
        .map(|w| address(w, &symbols))
        .collect::<Result<_>>()?;
    let started = std::time::Instant::now();
    let watch = std::mem::take(&mut m.watch);
    let mut stop = None;
    if let Some(from) = &args.from {
        let at = address(from, &symbols)?;
        match run_collecting(&mut m, args.limit, &[at], &mut audio) {
            Stop::Breakpoint(_) => {}
            s => stop = Some(s),
        }
    }
    m.watch = watch;
    if let Some(t) = &args.trace {
        let file = std::fs::File::create(t).map_err(|e| format!("{t}: {e}"))?;
        m.set_trace(Some(Box::new(std::io::BufWriter::new(file))));
    }
    let stop = match stop {
        Some(s) => s,
        None => run_collecting(&mut m, args.limit, &until, &mut audio),
    };
    let secs = started.elapsed().as_secs_f64();
    m.set_trace(None);
    print!("{}", report::report(&m, &stop, &symbols));
    if let Some(out) = &args.audio_out {
        write_audio(out, &audio)?;
        eprintln!(
            "{out}: {:.2} s of audio",
            audio.len() as f64 / wsp::RATE_1_07 as f64
        );
    }
    if let (Some(out), Some(c)) = (&args.card_out, &m.bus.sdhi.card) {
        let f = std::fs::File::create(out).map_err(|e| format!("{out}: {e}"))?;
        c.contents
            .write_image_file(f)
            .map_err(|e| format!("{out}: {e}"))?;
    }
    eprintln!(
        "{:.2} s, {:.1} M instructions/s",
        secs,
        m.cpu.instructions as f64 / secs.max(1e-9) / 1e6
    );
    match stop {
        Stop::Breakpoint(_) | Stop::Watchpoint { .. } => Ok(()),
        _ => Err(format!("{stop}").into()),
    }
}

/// Reads and checks scripts; a script that does not read is an error, not a failed check.
fn scripts(paths: &[String]) -> Result<Vec<Script>> {
    paths
        .iter()
        .map(|p| {
            Ok(Script::parse(
                p,
                &std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"))?,
            )?)
        })
        .collect()
}

/// `scripts` with the build's own files they put on the card (`build_files`), read from the
/// folder of the update file at `build`.
fn with_build_files(build: &str, mut scripts: Vec<Script>) -> Vec<Script> {
    let dir = std::path::Path::new(build)
        .parent()
        .unwrap_or(std::path::Path::new("."));
    for s in &mut scripts {
        s.load_build_files(|name| std::fs::read(dir.join(name)).ok());
    }
    scripts
}

/// The .toml files in `dir`, by name.
fn scripts_in(dir: &str) -> Result<Vec<String>> {
    let entries = std::fs::read_dir(dir)
        .map_err(|e| format!("{dir}: {e} (run from the repository's root, or give --scripts)"))?;
    let mut paths = Vec::new();
    for e in entries {
        let path = e.map_err(|e| format!("{dir}: {e}"))?.path();
        if path.extension().is_some_and(|x| x == "toml") {
            paths.push(path.to_string_lossy().into_owned());
        }
    }
    paths.sort();
    Ok(paths)
}

fn gate(path: &str, opts: &[&str]) -> Result<()> {
    let mut stock = "official/sp404sx_sys_v107/sp404sx_up.bin";
    let mut dirs = Vec::new();
    let mut rest = opts;
    loop {
        match rest {
            [] => break,
            ["--stock", file, more @ ..] => (stock, rest) = (file, more),
            ["--scripts", d, more @ ..] => {
                dirs.push(*d);
                rest = more;
            }
            _ => return Err(format!("bad gate options\n\n{USAGE}").into()),
        }
    }
    if dirs.is_empty() {
        dirs.push("tests/scripts");
    }
    let mut paths = Vec::new();
    for d in dirs {
        paths.extend(scripts_in(d)?);
    }
    let scripts = with_build_files(path, scripts(&paths)?);
    let started = std::time::Instant::now();
    let report = four0four_next_machine::gate::run(&read(path)?, &read(stock)?, &scripts);
    print!("{report}");
    eprintln!("{:.1} s", started.elapsed().as_secs_f64());
    if report.passed() {
        Ok(())
    } else {
        Err(format!("{path} did not pass the gate").into())
    }
}

fn script(path: &str, opts: &[&str]) -> Result<()> {
    let (mut shots, mut record, mut files) = (None, None, opts);
    loop {
        match files {
            ["--shots", dir, more @ ..] => (shots, files) = (Some(*dir), more),
            ["--record", dir, more @ ..] => (record, files) = (Some(*dir), more),
            _ => break,
        }
    }
    if files.is_empty() {
        return Err(format!("no script given\n\n{USAGE}").into());
    }
    let files: Vec<String> = files.iter().map(ToString::to_string).collect();
    let scripts = with_build_files(path, scripts(&files)?);
    let started = std::time::Instant::now();
    let save = shots.map(|d| shot::saver(d.into()));
    let shooter = save
        .as_ref()
        .map(|s| s as four0four_next_machine::script::Shooter);
    let keep = record.map(|dir| {
        move |s: &Script, t: &four0four_next_machine::timeline::Timeline| {
            let stem = Path::new(&s.file).file_stem().unwrap_or_default();
            let to = Path::new(dir).join(stem);
            let save = |ext: &str, bytes: &[u8]| {
                let to = to.with_extension(ext);
                std::fs::write(&to, bytes).map_err(|e| format!("{}: {e}", to.display()))
            };
            save("json", t.json().as_bytes())?;
            save("wav", &wav::write_frames(wsp::RATE_1_07, &t.audio))
        }
    });
    let recorder = keep
        .as_ref()
        .map(|k| k as four0four_next_machine::script::Keeper);
    let results =
        four0four_next_machine::script::run_all(&read(path)?, &scripts, shooter, recorder);
    let mut failed = 0;
    for (s, r) in scripts.iter().zip(&results) {
        match r {
            Ok(how) => println!("pass  {}: {how}", s.name),
            Err(why) => {
                failed += 1;
                println!("FAIL  {}: {why}", s.name);
            }
        }
    }
    eprintln!("{:.1} s", started.elapsed().as_secs_f64());
    match failed {
        0 => Ok(()),
        n => Err(format!("{n} of {} scripts failed", scripts.len()).into()),
    }
}

fn play(path: &str, opts: &[&str]) -> Result<()> {
    let args = run_args(opts)?;
    let file = read(path)?;
    let mut card = match args.card.as_deref() {
        Some(spec) => make_card(spec, args.card_size)?,
        // A card the build formats itself, as the gate's sessions use: 1.07 keeps its pad
        // settings on the card, and a card it did not format has none.
        None => {
            eprintln!("formatting a card with the build…");
            let blank = Card::formatted_on_pc(args.card_size)?;
            four0four_next_machine::operate::format_card(&file, blank)
                .map_err(|e| format!("{path}: formatting a card: {e}"))?
        }
    };
    put_files(&mut card, &args)?;
    let inputs = debugger::Inputs {
        card: Some(card),
        midi_file: midi_file(&args)?.map(|e| (e, args.midi_at)),
        line_in: line_in(&args)?.map(|f| (f, args.line_in_at)),
        effects: !args.no_effects,
    };
    let capture = args.audio_out.clone().map(|path| debugger::Capture {
        path,
        frames: Vec::new(),
    });
    let app = play::Player::new(
        file,
        inputs,
        play::line_in_name(args.line_in.as_deref()),
        args.card_out.clone(),
        capture,
    )
    .map_err(|e| format!("{path}: {e}"))?;
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("404Next")
            .with_inner_size([540.0, 1000.0]),
        ..Default::default()
    };
    eframe::run_native("404Next", options, Box::new(|_| Ok(Box::new(app))))
        .map_err(|e| format!("play window: {e}").into())
}

fn debug(path: &str, opts: &[&str]) -> Result<()> {
    let args = run_args(opts)?;
    let symbols = symbols(args.symbols.as_deref())?;
    let name = Path::new(path)
        .file_name()
        .map_or(path.into(), |n| n.to_string_lossy().into_owned());
    let card = match &args.card {
        Some(spec) => {
            let mut card = make_card(spec, args.card_size)?;
            put_files(&mut card, &args)?;
            Some(card)
        }
        None if !args.pads.is_empty() => return Err("--pad needs --card".into()),
        None => None,
    };
    let inputs = debugger::Inputs {
        card,
        midi_file: midi_file(&args)?.map(|e| (e, args.midi_at)),
        line_in: line_in(&args)?.map(|f| (f, args.line_in_at)),
        effects: !args.no_effects,
    };
    let capture = args.audio_out.clone().map(|path| debugger::Capture {
        path,
        frames: Vec::new(),
    });
    let app = debugger::Debugger::new(read(path)?, name, symbols, args.latch, inputs, capture)
        .map_err(|e| format!("{path}: {e}"))?;
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_inner_size([1500.0, 950.0]),
        ..Default::default()
    };
    eframe::run_native("404Next debugger", options, Box::new(|_| Ok(Box::new(app))))
        .map_err(|e| format!("debugger window: {e}").into())
}
