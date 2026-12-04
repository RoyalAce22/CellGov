//! The reader of a committed console capture frame. A frame is the
//! `CGOV` magic, a big-endian u32 payload length, and the payload.

use std::path::Path;

/// The tag that starts a frame.
const MAGIC: &[u8; 4] = b"CGOV";

/// The bytes of the magic and the length field.
const HEADER_BYTES: usize = 8;

/// The payload of the frame file at `path`. It is for tests.
///
/// # Panics
///
/// Panics when one of these holds:
///
/// - the file does not read;
/// - the file is shorter than the frame header;
/// - the file does not start with the `CGOV` magic;
/// - the payload length differs from the length in the header.
pub fn frame_payload(path: &Path) -> Vec<u8> {
    let frame = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let Some((header, payload)) = frame.split_at_checked(HEADER_BYTES) else {
        panic!(
            "{}: {} bytes is shorter than the frame header",
            path.display(),
            frame.len()
        );
    };
    let (magic, stated) = header.split_at(MAGIC.len());
    assert_eq!(magic, MAGIC, "{}: frame magic", path.display());
    let stated = u32::from_be_bytes([stated[0], stated[1], stated[2], stated[3]]);
    assert_eq!(
        payload.len() as u64,
        u64::from(stated),
        "{}: payload length against the header",
        path.display()
    );
    payload.to_vec()
}
