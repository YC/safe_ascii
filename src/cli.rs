use clap::Parser;
use std::{error, path::PathBuf};

/// Mode of conversion/suppression.
#[derive(clap::ValueEnum, Clone)]
pub(super) enum Mode {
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
pub(super) struct Args {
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
    pub(super) mode: Mode,

    /// Truncate
    #[arg(
        short = 't',
        long = "truncate",
        value_name = "truncate-length",
        long_help = "Length (bytes) to truncate at, -1 represents no truncation.",
        num_args(1),
        allow_negative_numbers = true,
        value_parser = parse_truncate,
        default_value_t = -1
    )]
    pub(super) truncate: i128,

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
    pub(super) exclude: Vec<String>,

    /// Files
    #[arg(
        value_name = "files",
        num_args(0..),
        long_help = "A list of files to process.
Use '-' for stdin."
    )]
    pub(super) files: Vec<PathBuf>,
}

fn parse_truncate(input: &str) -> Result<i128, String> {
    let value = input.parse::<i128>().map_err(|error| error.to_string())?;
    if value < -1 {
        Err("must be -1 or a non-negative integer".to_owned())
    } else {
        Ok(value)
    }
}

/// Parses exclude string
pub(super) fn parse_exclude(exclusions: Vec<String>) -> Result<[bool; 256], Box<dyn error::Error>> {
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
