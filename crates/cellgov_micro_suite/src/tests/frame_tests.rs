use std::path::PathBuf;

use cellgov_testkit::scratch::{scratch, ScratchDir};

use super::frame_payload;

/// A scratch directory and the path of a frame file in it that holds
/// `bytes`.
fn frame_file(bytes: &[u8]) -> (ScratchDir, PathBuf) {
    let dir = scratch();
    let path = dir.join("cgov_frame.bin");
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

/// A frame whose header states `stated` payload bytes, followed by
/// `payload`.
fn frame(stated: u32, payload: &[u8]) -> Vec<u8> {
    let mut bytes = b"CGOV".to_vec();
    bytes.extend_from_slice(&stated.to_be_bytes());
    bytes.extend_from_slice(payload);
    bytes
}

#[test]
fn a_frame_whose_length_matches_its_header_yields_its_payload() {
    let (_dir, path) = frame_file(&frame(6, &[1, 2, 3, 4, 5, 6]));
    assert_eq!(frame_payload(&path), [1, 2, 3, 4, 5, 6]);
}

#[test]
fn a_frame_with_an_empty_payload_yields_no_bytes() {
    let (_dir, path) = frame_file(&frame(0, &[]));
    assert_eq!(frame_payload(&path), Vec::<u8>::new());
}

#[test]
#[should_panic(expected = "payload length against the header")]
fn a_frame_with_trailing_bytes_is_refused() {
    let (_dir, path) = frame_file(&frame(4, &[1, 2, 3, 4, 5]));
    frame_payload(&path);
}

#[test]
#[should_panic(expected = "payload length against the header")]
fn a_frame_with_a_truncated_payload_is_refused() {
    let (_dir, path) = frame_file(&frame(8, &[1, 2, 3, 4]));
    frame_payload(&path);
}

#[test]
#[should_panic(expected = "frame magic")]
fn a_frame_with_another_magic_is_refused() {
    let mut bytes = frame(4, &[1, 2, 3, 4]);
    bytes[3] = b'X';
    let (_dir, path) = frame_file(&bytes);
    frame_payload(&path);
}

#[test]
#[should_panic(expected = "shorter than the frame header")]
fn a_file_shorter_than_the_header_is_refused() {
    let (_dir, path) = frame_file(b"CGOV\0\0");
    frame_payload(&path);
}

#[test]
fn a_missing_file_is_refused_with_its_path_and_the_read_error() {
    let dir = scratch();
    let path = dir.join("cgov_frame.bin");
    let payload = std::panic::catch_unwind(|| frame_payload(&path)).unwrap_err();
    let message = payload
        .downcast_ref::<String>()
        .expect("a formatted panic message");
    // "os error 2" is the not-found code of both Windows and Linux.
    assert!(
        message.contains(&path.display().to_string()) && message.contains("os error 2"),
        "{message}"
    );
}
