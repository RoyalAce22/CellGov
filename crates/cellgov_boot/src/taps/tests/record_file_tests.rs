use std::io::Write;

use super::*;

/// A writer that accepts `budget` bytes and refuses every write after.
struct Refusing {
    written: Vec<u8>,
    budget: usize,
}

impl Write for Refusing {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.written.len() + buf.len() > self.budget {
            return Err(std::io::Error::other("disk full"));
        }
        self.written.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn the_header_leads_and_each_record_follows_it_whole() {
    let mut file = RecordFile::over(Vec::new(), b"HEAD").unwrap();
    file.append(b"one");
    file.append(b"two");
    assert!(file.take_failure().is_none());
    assert_eq!(file.into_inner(), b"HEADonetwo");
}

#[test]
fn the_first_failed_write_is_held_once_and_ends_the_capture() {
    let out = Refusing {
        written: Vec::new(),
        budget: 7,
    };
    let mut file = RecordFile::over(out, b"HEAD").unwrap();
    file.append(b"abc");
    assert!(file.take_failure().is_none(), "the budget holds abc");
    file.append(b"def");
    file.append(b"g");
    assert_eq!(
        file.take_failure().map(|e| e.to_string()).as_deref(),
        Some("disk full")
    );
    assert!(file.take_failure().is_none(), "taken once");
    file.append(b"");
    file.append(b"h");
    assert!(
        file.take_failure().is_none(),
        "after the failure, nothing is written and nothing fails"
    );
    assert_eq!(file.into_inner().written, b"HEADabc");
}
