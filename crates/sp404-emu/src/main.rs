//! `sp404-emu`: runs SP-404SX/A update files. Emulator commands arrive with milestone steps E4 to E10.

mod debugger;
mod midi_port;
mod panel_view;

use std::path::Path;
use std::process::ExitCode;

use sp404_image::{UpdateFile, repack};
use sp404_machine::card::{self, Card};
use sp404_machine::clock::ms;
use sp404_machine::midi;
use sp404_machine::{Machine, Options, Stop, Symbols, UnknownAccess, report};

/// The symbols shipped for 1.07, used unless `--symbols` replaces them.
const SYMBOLS: &str = include_str!("../../../symbols/1.07.sym");

const USAGE: &str = "usage:
  sp404-emu run <update-file> [options]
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
      --midi <file.mid>  play a Standard MIDI File into MIDI IN
      --midi-at <ms>     machine time at which the file starts (default 3500: the Play page is up)
  sp404-emu gate <update-file> [--stock <file>]
      The flash gate: boots the build with a card without an update file (to the update check,
      then the Play page), then with Roland's file on the card (the update must flash it), then
      power-cycles into the flashed firmware. Exit status 0 only if every check passes.
      --stock <file>     Roland's 1.07 file (default: official/sp404sx_sys_v107/sp404sx_up.bin)
  sp404-emu debug <update-file> [--latch] [--symbols <file>] [--card <dir|image|blank>]
                 [--midi <file.mid>] [--midi-at <ms>]
      Direct boot in the debugger window (registers, disassembly, breakpoints, memory, trace,
      unknown-access log, panel, MIDI IN from a host port). F5 runs or pauses, F10 steps.
  sp404-emu image info <update-file>
  sp404-emu image unpack <update-file> <image-out>
  sp404-emu image repack <original-update-file> <new-image> <update-file-out>

Keep Roland's file and everything made from it (images, repacked files) in official/ or outside the repo.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["run", file, opts @ ..] => run(file, opts),
        ["debug", file, opts @ ..] => debug(file, opts),
        ["gate", file, opts @ ..] => gate(file, opts),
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
    midi: Option<String>,
    midi_at: u64,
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
        midi: None,
        midi_at: 3500,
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
            "--midi" => a.midi = Some(value()?),
            "--midi-at" => a.midi_at = value()?.parse().map_err(|_| "bad --midi-at")?,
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
        return Ok(Card::from_image(&read(spec)?));
    };
    card.map_err(|e| format!("{spec}: {e}").into())
}

/// The events of `--midi`, if given.
fn midi_file(args: &RunArgs) -> Result<Option<Vec<midi::Event>>> {
    let Some(path) = &args.midi else {
        return Ok(None);
    };
    let events = midi::read_file(&read(path)?).map_err(|e| format!("{path}: {e}"))?;
    Ok(Some(events))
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
        ..Options::default()
    };
    let mut m = Machine::direct_boot(&read(path)?, &options).map_err(|e| format!("{path}: {e}"))?;
    if let Some(spec) = &args.card {
        m.bus.sdhi.insert(make_card(spec, args.card_size)?);
    }
    if let Some(events) = midi_file(&args)? {
        midi::schedule(&mut m.bus, &events, ms(args.midi_at));
    }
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
        match m.run(args.limit, &[at]) {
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
        None => m.run(args.limit.saturating_sub(m.cpu.instructions), &until),
    };
    let secs = started.elapsed().as_secs_f64();
    m.set_trace(None);
    print!("{}", report::report(&m, &stop, &symbols));
    if let (Some(out), Some(c)) = (&args.card_out, &m.bus.sdhi.card) {
        let mut f =
            std::io::BufWriter::new(std::fs::File::create(out).map_err(|e| format!("{out}: {e}"))?);
        c.contents
            .write_image(&mut f)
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

fn gate(path: &str, opts: &[&str]) -> Result<()> {
    let stock = match opts {
        [] => "official/sp404sx_sys_v107/sp404sx_up.bin",
        ["--stock", file] => file,
        _ => return Err(format!("bad gate options\n\n{USAGE}").into()),
    };
    let started = std::time::Instant::now();
    let report = sp404_machine::gate::run(&read(path)?, &read(stock)?);
    print!("{report}");
    eprintln!("{:.1} s", started.elapsed().as_secs_f64());
    if report.passed() {
        Ok(())
    } else {
        Err(format!("{path} did not pass the gate").into())
    }
}

fn debug(path: &str, opts: &[&str]) -> Result<()> {
    let args = run_args(opts)?;
    let symbols = symbols(args.symbols.as_deref())?;
    let name = Path::new(path)
        .file_name()
        .map_or(path.into(), |n| n.to_string_lossy().into_owned());
    let card = match &args.card {
        Some(spec) => Some(make_card(spec, args.card_size)?),
        None => None,
    };
    let midi_file = midi_file(&args)?.map(|e| (e, args.midi_at));
    let app = debugger::Debugger::new(read(path)?, name, symbols, args.latch, card, midi_file)
        .map_err(|e| format!("{path}: {e}"))?;
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_inner_size([1500.0, 950.0]),
        ..Default::default()
    };
    eframe::run_native("SP-404 emulator", options, Box::new(|_| Ok(Box::new(app))))
        .map_err(|e| format!("debugger window: {e}").into())
}
