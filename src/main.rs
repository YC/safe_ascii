#![warn(clippy::pedantic)]

mod block_converter;
mod cli;

use block_converter::BlockConverter;
use clap::Parser;
use cli::{Args, Mode, parse_exclude};
use safe_ascii::{AsciiMapping, map_suppress, map_to_escape, map_to_mnemonic};
use std::{
    env,
    fs::File,
    io::{self, Read, Write},
    process,
};

const BLOCK_SIZE: usize = 16 * 1024;

fn main() -> Result<(), io::Error> {
    let args = Args::parse();
    let exclude = match parse_exclude(args.exclude) {
        Ok(exclude) => exclude,
        Err(e) => {
            eprintln!("{e}");
            process::exit(1);
        }
    };

    let map_fn = match args.mode {
        Mode::Mnemonic => map_to_mnemonic,
        Mode::Escape => map_to_escape,
        Mode::Suppress => map_suppress,
    };
    let mapping = AsciiMapping::new(&map_fn, exclude);

    let mut truncate = args.truncate;

    // Use stdin if no files are specified
    if args.files.is_empty() {
        // Early return if no more chars should be printed
        if truncate == 0 {
            return Ok(());
        }

        try_process(&mut io::stdin(), &mapping, &mut truncate)?;
    }

    for filename in &args.files {
        // Early return if no more chars should be printed, to avoid opening further files
        if truncate == 0 {
            return Ok(());
        }

        if filename == "-" {
            try_process(&mut io::stdin(), &mapping, &mut truncate)?;
            continue;
        }

        let file = File::open(filename);
        match file {
            Ok(mut file) => try_process(&mut file, &mapping, &mut truncate)?,
            Err(err) => {
                eprintln!(
                    "{}: {}: {}",
                    env::args_os()
                        .next()
                        .expect("Cannot obtain executable name")
                        .to_string_lossy(),
                    filename.display(),
                    err
                );
                std::process::exit(1);
            }
        }
    }

    Ok(())
}

/// Wrapper for process function, to handle SIGPIPE.
fn try_process<R: Read>(
    reader: &mut R,
    mapping: &AsciiMapping,
    truncate: &mut i128,
) -> Result<(), io::Error> {
    let result = {
        let stdout = io::stdout();
        let mut writer = stdout.lock();
        process(reader, &mut writer, mapping, truncate)
    };

    if let Err(e) = result {
        if e.kind() == io::ErrorKind::BrokenPipe {
            std::process::exit(141);
        }
        Err(e)?;
    }
    Ok(())
}

/// Read from input reader, perform conversion, and write to output.
fn process<R: Read, W: Write>(
    reader: &mut R,
    writer: &mut W,
    mapping: &AsciiMapping,
    truncate: &mut i128,
) -> Result<(), io::Error> {
    let mut buf: [u8; BLOCK_SIZE] = [0; BLOCK_SIZE];
    let mut converter = BlockConverter::new(BLOCK_SIZE, mapping);

    while *truncate != 0 {
        // Read up to min(remaining truncate limit, block size) bytes
        // When truncate is negative, it is not parseable as usize
        let read_len = usize::try_from(*truncate)
            .unwrap_or(BLOCK_SIZE)
            .min(BLOCK_SIZE);
        let n = match reader.read(&mut buf[..read_len]) {
            Ok(0) => break, // no more input
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };

        if *truncate < 0 {
            // No truncate limit
            writer.write_all(converter.convert(&buf[..n]))?;
            writer.flush()?;
        } else if *truncate > n as i128 {
            // Won't reach limit in this block
            writer.write_all(converter.convert(&buf[..n]))?;
            *truncate -= n as i128;
            writer.flush()?;
        } else {
            // Will reach limit within this block
            #[allow(clippy::cast_sign_loss)]
            writer.write_all(converter.convert(&buf[..*truncate as usize]))?;
            *truncate = 0;
            writer.flush()?;
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/verify_process.rs"]
mod verify_process;
