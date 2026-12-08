//! `sp404-emu`: runs SP-404SX/A update files. Emulator commands arrive with milestone steps E4 to E10.

use std::path::Path;
use std::process::ExitCode;

use sp404_image::{UpdateFile, repack};

const USAGE: &str = "usage:
  sp404-emu image info <update-file>
  sp404-emu image unpack <update-file> <image-out>
  sp404-emu image repack <original-update-file> <new-image> <update-file-out>

Keep Roland's file and everything made from it (images, repacked files) in official/ or outside the repo.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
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
