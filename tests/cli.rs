#![cfg(target_os = "linux")]

use std::{
    fs::OpenOptions,
    io::Write,
    process::{Command, Stdio},
};

#[test]
fn truncated_output_reports_flush_failure() {
    for input in [b"A".as_slice(), b"ABC".as_slice()] {
        let sink = OpenOptions::new().write(true).open("/dev/full").unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_safe-ascii"))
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
