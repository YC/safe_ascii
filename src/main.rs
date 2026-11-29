#![warn(clippy::pedantic)]

mod block_converter;

use block_converter::BlockConverter;
use clap::Parser;
use safe_ascii::{AsciiMapping, map_suppress, map_to_escape, map_to_mnemonic};
use std::{
    env, error,
    fs::File,
    io::{self, BufReader, Read, Write},
    process,
};

const BLOCK_SIZE: usize = 16 * 1024;

/// Mode of conversion/suppression.
#[derive(clap::ValueEnum, Clone)]
enum Mode {
    /// Abbreviation, e.g. (NUL), (SP), (LF)
    Mnemonic,
    /// Hex sequence, e.g. \x00, \x20, \x0a
    Escape,
    /// Suppress non-printable characters
    Suppress,
}

/// CLI Definition for clap
#[derive(Parser)]
#[command(author, version, about)]
struct Args {
    /// Mode
    #[arg(
        value_enum,
        short = 'm',
        long = "mode",
        value_name = "mnemonic|escape|suppress",
        default_value = "mnemonic",
        num_args(1),
        long_help = "Mode of character conversion/suppression."
    )]
    mode: Mode,

    /// Truncate
    #[arg(
        short = 't',
        long = "truncate",
        value_name = "truncate-length",
        long_help = "Length (bytes) to truncate at, -1 represents no truncation.",
        num_args(1),
        default_value_t = -1
    )]
    truncate: i128,

    /// Exclude
    #[arg(
        short = 'x',
        long = "exclude",
        value_name = "exclude-characters",
        value_delimiter = ',',
        long_help = "Comma-delimited decimal values of non-printable characters to print (empty string for none).
(9 is HT (tab), 10 is NL (newline), 13 is CR (carriage return), 32 is SP (space))",
        num_args(1),
        required = false,
        default_value = "10,32"
    )]
    exclude: Vec<String>,

    /// Files
    #[arg(
        value_name = "files",
        num_args(0..),
        long_help = "A list of files to process.
Use '-' for stdin."
    )]
    files: Vec<String>,
}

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
            Ok(file) => try_process(&mut BufReader::new(file), &mapping, &mut truncate)?,
            Err(err) => {
                eprintln!(
                    "{}: {}: {}",
                    env::args().next().expect("Cannot obtain executable name"),
                    filename,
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
    if let Err(e) = process(reader, mapping, truncate) {
        if e.kind() == io::ErrorKind::BrokenPipe {
            std::process::exit(141);
        }
        Err(e)?;
    }
    Ok(())
}

/// Read from input reader, perform conversion, and write to stdout.
fn process<R: Read>(
    reader: &mut R,
    mapping: &AsciiMapping,
    truncate: &mut i128,
) -> Result<(), io::Error> {
    let stdout = io::stdout();
    let mut handle = stdout.lock();

    let mut buf: [u8; BLOCK_SIZE] = [0; BLOCK_SIZE];
    let mut converter = BlockConverter::new(BLOCK_SIZE, mapping);

    loop {
        let n = reader.read(&mut buf[..])?;
        if n == 0 {
            break; // no more input
        }

        if *truncate < 0 {
            // No truncate limit
            handle.write_all(converter.convert(&buf[..n]))?;
            handle.flush()?;
        } else if *truncate > n as i128 {
            // Won't reach limit in this block
            handle.write_all(converter.convert(&buf[..n]))?;
            *truncate -= n as i128;
            handle.flush()?;
        } else {
            // Will reach limit within this block
            #[allow(clippy::cast_sign_loss)]
            handle.write_all(converter.convert(&buf[..*truncate as usize]))?;
            *truncate = 0;
            handle.flush()?;
            break;
        }
    }
    Ok(())
}

/// Parses exclude string
fn parse_exclude(exclusions: Vec<String>) -> Result<[bool; 256], Box<dyn error::Error>> {
    // Initialize to false
    let mut exclude: [bool; 256] = [false; 256];

    // Don't print any non-printable characters
    if let [s] = exclusions.as_slice()
        && s.is_empty()
    {
        return Ok(exclude);
    }

    // Split by comma, parse into int, set index of exclude array
    for exclusion in exclusions {
        if let Ok(i) = str::parse::<u8>(&exclusion) {
            exclude[i as usize] = true;
        } else {
            Err(format!(
                "Error: Encountered unparsable value \"{exclusion}\" in exclusion list"
            ))?;
        }
    }
    Ok(exclude)
}

#[cfg(test)]
#[path = "../tests/unit/verify_cli.rs"]
mod verify_cli;
