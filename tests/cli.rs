use std::{
    io::{self, Write},
    process::{Command, Output, Stdio},
};

const PROGRAM_PATH: &str = env!("CARGO_BIN_EXE_safe-ascii");

fn run_with_input(args: &[&str], input: &[u8]) -> Output {
    let mut process = Command::new(PROGRAM_PATH)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    // Write input while reading output to avoid pipe deadlocks.
    // https://doc.rust-lang.org/std/process/index.html#handling-io
    let mut stdin = process.stdin.take().unwrap();
    let input = input.to_vec();
    let writer = std::thread::spawn(move || stdin.write_all(&input));

    let output = process.wait_with_output().unwrap();
    match writer.join().unwrap() {
        Ok(()) => {}
        // A successful truncation can close stdin before the write completes.
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe && output.status.success() => {}
        Err(error) => panic!("failed to write child stdin: {error}"),
    }

    output
}

// Compares output of stdin and file inputs
#[test]
fn stdin_direct() {
    // safe-ascii -t 1000 ./safe-ascii
    let file_output = Command::new(PROGRAM_PATH)
        .args([PROGRAM_PATH, "-t", "1000"])
        .output()
        .unwrap();

    // safe-ascii -t 1000 < ./safe-ascii
    let file = std::fs::read(PROGRAM_PATH).unwrap();
    let stdin_output = run_with_input(&["-t", "1000"], &file[0..1000]);

    assert_eq!(0, file_output.status.code().unwrap());
    assert_eq!(0, stdin_output.status.code().unwrap());
    assert_eq!(&file_output.stdout, &stdin_output.stdout);
}

#[test]
fn files_many() {
    let file_output = Command::new(PROGRAM_PATH)
        .args(["Cargo.toml"])
        .output()
        .unwrap();

    let file_output_double = Command::new(PROGRAM_PATH)
        .args(["Cargo.toml", "Cargo.toml", "Cargo.toml"])
        .output()
        .unwrap();

    assert_eq!(
        file_output.stdout.len() * 3,
        file_output_double.stdout.len()
    );
}

#[test]
fn truncation() {
    let output = run_with_input(&["-t", "2"], &[0, 48, 48]);
    assert_eq!(0, output.status.code().unwrap());
    assert_eq!("(NUL)0", String::from_utf8(output.stdout).unwrap());
}

#[cfg(target_os = "linux")]
#[test]
fn truncation_preserves_unread_file_stream() {
    use std::{fs::File, io::Read, os::fd::OwnedFd};

    let mut producer = Command::new(PROGRAM_PATH)
        .arg("--version")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = File::from(OwnedFd::from(producer.stdout.take().unwrap()));
    assert!(producer.wait().unwrap().success());

    let output = Command::new(PROGRAM_PATH)
        .args(["-t", "2", "/proc/self/fd/0"])
        .stdin(input.try_clone().unwrap())
        .output()
        .unwrap();
    let mut unread = Vec::new();
    input.read_to_end(&mut unread).unwrap();

    let input = format!("safe-ascii {}\n", env!("CARGO_PKG_VERSION"));
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, &input.as_bytes()[..2]);
    assert_eq!(unread, &input.as_bytes()[2..]);
}

#[test]
fn no_truncation_with_minus_one() {
    for option in ["-t", "--truncate"] {
        let output = run_with_input(&[option, "-1"], &[0, 48, 48]);
        assert_eq!(output.status.code(), Some(0), "{option}");
        assert_eq!(output.stdout, b"(NUL)00", "{option}");
    }
}

#[test]
fn rejects_truncation_below_minus_one() {
    let minimum = i128::MIN.to_string();
    for (option, value) in [("-t", "-2"), ("--truncate", minimum.as_str())] {
        let output = run_with_input(&[option, value], &[]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{option} {value}: {stderr}");
        assert!(output.stdout.is_empty(), "{option} {value}");
        assert!(
            stderr.contains("must be -1 or a non-negative integer"),
            "{option} {value}: {stderr}"
        );
    }
}

#[test]
fn mode_escape() {
    let output = run_with_input(&["-m", "escape"], &[0, 48]);
    assert_eq!(0, output.status.code().unwrap());
    assert_eq!("\\x00\\x30", String::from_utf8(output.stdout).unwrap());
}

#[test]
fn mode_mnemonic() {
    let output = run_with_input(&["-m", "mnemonic"], &[0, 48]);
    assert_eq!(0, output.status.code().unwrap());
    assert_eq!("(NUL)0", String::from_utf8(output.stdout).unwrap());
}

#[test]
fn mode_suppress() {
    let output = run_with_input(&["-m", "suppress"], &[0, 48]);
    assert_eq!(0, output.status.code().unwrap());
    assert_eq!("0", String::from_utf8(output.stdout).unwrap());
}

#[test]
fn bad_suppression_list() {
    let output = run_with_input(&["-x", "whatever"], &[]);

    assert_eq!(1, output.status.code().unwrap());
    assert_eq!("", String::from_utf8(output.stdout).unwrap());
    assert_eq!(
        "Error: Encountered unparsable value \"whatever\" in exclusion list\n",
        String::from_utf8(output.stderr).unwrap()
    );
}

#[test]
fn non_existent_file() {
    let output = run_with_input(&["non-exist.file"], &[]);

    assert_eq!(1, output.status.code().unwrap());
    assert_eq!("", String::from_utf8(output.stdout).unwrap());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("non-exist.file: No such file or directory")
    );
}

#[cfg(unix)]
#[test]
fn non_utf8_filename() {
    use std::{
        ffi::OsString,
        fs::OpenOptions,
        os::unix::ffi::OsStringExt,
        time::{SystemTime, UNIX_EPOCH},
    };

    // Create input file with a non-UTF-8 filename
    let mut name = format!(
        "safe-ascii-{}-{}-",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    )
    .into_bytes();
    name.push(0xff);
    let path = std::env::temp_dir().join(OsString::from_vec(name));

    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .unwrap();
    file.write_all(b"\0A").unwrap();
    drop(file);

    // Run the program with the non-UTF-8 filename as input
    let result = Command::new(PROGRAM_PATH).arg(&path).output();
    let output = result.unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, b"(NUL)A");

    // Remove the file and check error reporting
    std::fs::remove_file(&path).unwrap();
    let output = Command::new(PROGRAM_PATH).arg(&path).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("No such file or directory"));
}

#[cfg(unix)]
#[test]
fn non_utf8_program_name_reports_file_error() {
    use std::{
        ffi::OsString,
        os::unix::{ffi::OsStringExt, process::CommandExt},
    };

    let output = Command::new(PROGRAM_PATH)
        .arg0(OsString::from_vec(b"safe-ascii-\xff".to_vec()))
        .arg("non-exist.file")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("non-exist.file: No such file or directory")
    );
}

#[test]
fn empty_exclusion() {
    let output = run_with_input(&["-x", ""], &[0, 10, 32, 48]);
    assert_eq!(0, output.status.code().unwrap());
    assert_eq!("(NUL)(LF)(SP)0", String::from_utf8(output.stdout).unwrap());
}

#[test]
fn single_exclusion() {
    // Only newline (10) is excluded from conversion
    let output = run_with_input(&["-x", "10"], &[0, 10, 32, 48]);
    assert_eq!(0, output.status.code().unwrap());
    assert_eq!("(NUL)\n(SP)0", String::from_utf8(output.stdout).unwrap());
}

#[test]
fn truncation_spans_buffer_boundary() {
    // Buffer size is 16KB (16384 bytes), truncate in the middle of second buffer
    let output = run_with_input(&["-t", "17000", "-m", "escape"], &[b'A'; 20000]);
    assert_eq!(0, output.status.code().unwrap());
    // Each byte becomes \xNN (4 chars)
    assert_eq!(output.stdout.len(), 17000 * 4);
}

#[test]
fn large_input_and_output() {
    let input = vec![b'A'; 2 * 1024 * 1024];
    let output = run_with_input(&["-m", "escape"], &input);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stdout, b"\\x41".repeat(input.len()));
}

#[test]
fn truncation_closes_stdin_early() {
    let input = vec![b'A'; 2 * 1024 * 1024];
    let output = run_with_input(&["-t", "1"], &input);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stdout, b"A");
}

#[test]
fn empty_input() {
    let output = run_with_input(&[], &[]);
    assert_eq!(0, output.status.code().unwrap());
    assert!(output.stdout.is_empty());
}

#[cfg(target_os = "linux")]
#[test]
fn truncated_output_reports_flush_failure() {
    use std::fs::OpenOptions;

    for input in [b"A".as_slice(), b"ABC".as_slice()] {
        let sink = OpenOptions::new().write(true).open("/dev/full").unwrap();
        let mut child = Command::new(PROGRAM_PATH)
            .args(["-t", "1"])
            .stdin(Stdio::piped())
            .stdout(sink)
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();

        child.stdin.take().unwrap().write_all(input).unwrap();
        let output = child.wait_with_output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "input: {input:?}; {stderr}");
        assert!(stderr.contains("No space left on device"), "{stderr}");
    }
}
