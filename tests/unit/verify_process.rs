use super::process;
use safe_ascii::{AsciiMapping, map_to_mnemonic};
use std::io::{self, Read};

struct FaultyReader<'a> {
    input: &'a [u8],
    errors_on_calls: &'a [(usize, io::ErrorKind)],
    calls: usize,
}

impl Read for FaultyReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.calls += 1;

        // Check if this call should produce an error
        if let Some((_, kind)) = self
            .errors_on_calls
            .iter()
            .find(|(call, _)| *call == self.calls)
        {
            return Err((*kind).into());
        }

        // Successful read, return up to 2 bytes from input
        let len = buf.len().min(2);
        self.input.read(&mut buf[..len])
    }
}

#[test]
fn retries_interrupted_reads() {
    let mapping = AsciiMapping::new(&map_to_mnemonic, [false; 256]);
    // 1 and 2 are interrupted
    // 3 is successful read, of "A\0"
    // 4 is interrupted
    // 5 is successful read, of "B", reaching the truncate limit
    let interruptions = [
        (1, io::ErrorKind::Interrupted),
        (2, io::ErrorKind::Interrupted),
        (4, io::ErrorKind::Interrupted),
    ];
    let mut reader = FaultyReader {
        input: b"A\0BC",
        errors_on_calls: &interruptions,
        calls: 0,
    };
    let mut truncate = 3;
    let mut output = Vec::new();

    process(&mut reader, &mut output, &mapping, &mut truncate).unwrap();

    assert_eq!(output, b"A(NUL)B");
    assert_eq!(truncate, 0);
    assert_eq!(reader.input, b"C");
}

#[test]
fn propagates_other_read_errors() {
    let mapping = AsciiMapping::new(&map_to_mnemonic, [false; 256]);
    let errors = [
        (1, io::ErrorKind::Interrupted),
        (3, io::ErrorKind::PermissionDenied),
    ];
    let mut reader = FaultyReader {
        input: b"A\0BC",
        errors_on_calls: &errors,
        calls: 0,
    };
    let mut truncate = 3;
    let mut output = Vec::new();

    let error = process(&mut reader, &mut output, &mapping, &mut truncate).unwrap_err();

    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(output, b"A(NUL)");
    assert_eq!(truncate, 1);
    assert_eq!(reader.input, b"BC");
}
