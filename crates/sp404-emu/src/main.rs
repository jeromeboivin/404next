//! `sp404-emu`: runs SP-404SX/A update files. Emulator commands arrive with milestone steps E4 to E10.

mod debugger;

use std::path::Path;
use std::process::ExitCode;

use sp404_image::{UpdateFile, repack};
use sp404_machine::{Machine, Options, Stop, Symbols, UnknownAccess, report};

/// The symbols shipped for 1.07, used unless `--symbols` replaces them.
const SYMBOLS: &str = include_str!("../../../symbols/1.07.sym");

const USAGE: &str = "usage:
  sp404-emu run <update-file> [options]
      Direct boot, then run until something stops the machine; print a report.
      --limit <n>        stop after n instructions (default 100000000)
      --until <addr|sym> stop when the PC reaches this address or symbol (repeatable)
      --latch            log unknown accesses and carry on, instead of stopping at the first
      --trace <file>     write one line per instruction (large: about 100 bytes each)
      --symbols <file>   add or override symbols (default: symbols/1.07.sym)
  sp404-emu debug <update-file> [--latch] [--symbols <file>]
      Direct boot in the debugger window (registers, disassembly, breakpoints, memory, trace,
      unknown-access log). F5 runs or pauses, F10 steps.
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
    latch: bool,
    trace: Option<String>,
    symbols: Option<String>,
}

fn run_args(opts: &[&str]) -> Result<RunArgs> {
    let mut a = RunArgs {
        limit: 100_000_000,
        until: vec![],
        latch: false,
        trace: None,
        symbols: None,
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
            "--latch" => a.latch = true,
            "--trace" => a.trace = Some(value()?),
            "--symbols" => a.symbols = Some(value()?),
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
    if let Some(t) = &args.trace {
        let file = std::fs::File::create(t).map_err(|e| format!("{t}: {e}"))?;
        m.set_trace(Some(Box::new(std::io::BufWriter::new(file))));
    }
    let started = std::time::Instant::now();
    let stop = m.run(args.limit, &until);
    let secs = started.elapsed().as_secs_f64();
    m.set_trace(None);
    print!("{}", report::report(&m, &stop, &symbols));
    eprintln!(
        "{:.2} s, {:.1} M instructions/s",
        secs,
        m.cpu.instructions as f64 / secs.max(1e-9) / 1e6
    );
    match stop {
        Stop::Breakpoint(_) => Ok(()),
        _ => Err(format!("{stop}").into()),
    }
}

fn debug(path: &str, opts: &[&str]) -> Result<()> {
    let args = run_args(opts)?;
    let symbols = symbols(args.symbols.as_deref())?;
    let name = Path::new(path)
        .file_name()
        .map_or(path.into(), |n| n.to_string_lossy().into_owned());
    let app = debugger::Debugger::new(read(path)?, name, symbols, args.latch)
        .map_err(|e| format!("{path}: {e}"))?;
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_inner_size([1500.0, 950.0]),
        ..Default::default()
    };
    eframe::run_native("SP-404 emulator", options, Box::new(|_| Ok(Box::new(app))))
        .map_err(|e| format!("debugger window: {e}").into())
}
