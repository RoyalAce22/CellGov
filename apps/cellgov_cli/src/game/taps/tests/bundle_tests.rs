//! Two watches naming one capture are refused before either file
//! exists, and each event has its level in the boot log.

use super::{event_line, open};
use cellgov_boot::taps::{WatchEvent, WatchKind};

use crate::boot_log::Level;
use crate::game::taps::error::TapError;
use crate::game::taps::specs::{parse_sample, parse_store};

#[test]
fn two_watches_naming_one_capture_are_refused_before_either_file_exists() {
    let dir = cellgov_testkit::scratch::scratch_labeled("taps_bundle_shared");
    let path = dir.join("shared.bin");
    let same = dir.join(".").join("shared.bin");
    let store = parse_store(Some("1000:10"), path.to_str())
        .unwrap()
        .unwrap();
    let sample = parse_sample(Some("100:4"), same.to_str(), None)
        .unwrap()
        .unwrap();
    let err = open(None, Some(store), Some(sample))
        .err()
        .expect("a shared capture path is refused");
    assert!(
        matches!(
            err,
            TapError::SharedCapture {
                first: "store-watch",
                second: "value-sample",
                ..
            }
        ),
        "{err}"
    );
    assert!(!path.exists(), "no capture is created");
}

#[test]
fn an_event_that_loses_records_is_a_warning_and_a_resolved_nid_is_debug_output() {
    let error = std::io::Error::other("disk full");
    let rows = [
        (
            WatchEvent::Bound("resolved"),
            Level::Debug,
            "[cellgov] hle-return-watch: resolved",
        ),
        (
            WatchEvent::Unwatched("not present"),
            Level::Warn,
            "[cellgov] hle-return-watch: not present",
        ),
        (
            WatchEvent::WriteFailed {
                watch: WatchKind::Store,
                error: &error,
            },
            Level::Warn,
            "[cellgov] store-watch: write failed: disk full; the capture is truncated from here",
        ),
    ];
    for (event, level, line) in rows {
        assert_eq!(event_line(event), (level, line.to_string()));
    }
}
