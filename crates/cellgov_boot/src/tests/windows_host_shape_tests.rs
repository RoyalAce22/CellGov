//! The host-path shapes that Windows reads as another file or a
//! device, refused the same way for a mount `host`, a mount override
//! value and a content `host_path`.

use super::*;
use crate::content::{register_content_blobs, ContentRegisterError};
use crate::manifest::{ContentEntry, ContentManifest};

const DOUBLE_SLASH: &str =
    "host must not start with '//'; Windows reads it as a UNC share or a device path";
const COLON: &str = "host must not contain ':'; Windows reads it as a drive or an NTFS stream name";
const TRAILING: &str = "host segments must not end in '.' or ' '; Windows drops that tail";
const DEVICE: &str = "host must not name a Windows device (CON, PRN, AUX, NUL, CONIN$, \
                      CONOUT$, or a COM or LPT port) in any segment";

/// `(case, host, reason)`: each host and the rule it breaks.
const REFUSED: &[(&str, &str, &str)] = &[
    ("unc share", "//server/share/x", DOUBLE_SLASH),
    ("device namespace", "//./COM1", DOUBLE_SLASH),
    ("long-path namespace", "//?/C:/x", DOUBLE_SLASH),
    ("three leading slashes", "///x", DOUBLE_SLASH),
    ("alternate data stream", "Data/a.xml:s", COLON),
    ("colon in a rooted path", "/abs/a:b", COLON),
    ("trailing dot", "Data/a.", TRAILING),
    ("trailing space", "Data/a /b", TRAILING),
    ("device name", "Data/CON", DEVICE),
    ("lower-case device name", "data/nul", DEVICE),
    ("device name with an extension", "Data/aux.txt", DEVICE),
    (
        "device name with a trailing space before the extension",
        "Data/Prn .x",
        DEVICE,
    ),
    ("numbered port", "/abs/COM9/x", DEVICE),
    ("superscript port", "LPT\u{b9}", DEVICE),
    ("console input", "CONIN$", DEVICE),
];

fn content_refusal(host_path: &str) -> String {
    let manifest = ContentManifest {
        override_base_env: None,
        files: vec![ContentEntry {
            guest_path: "/app_home/x".to_string(),
            host_path: host_path.to_string(),
        }],
    };
    let mut host = Lv2Host::new();
    let err = register_content_blobs(
        &manifest,
        Path::new("/unused"),
        None,
        &[PathBuf::from("/unused_base")],
        &mut host,
    )
    .expect_err("a refused host_path stops the provider");
    match err {
        ContentRegisterError::InvalidHostPath { reason, .. } => reason,
        other => panic!("expected InvalidHostPath, got {other:?}"),
    }
}

fn mount_refusal(entry: MountEntry, env_value: Option<&str>) -> String {
    let mut host = Lv2Host::new();
    let err = register_mounts(
        &[entry],
        Path::new("/unused"),
        &[],
        |_| env_value.map(str::to_string),
        &mut host,
    )
    .expect_err("a refused host stops the provider");
    match err {
        MountRegisterError::InvalidHost { reason, .. } => reason,
        other => panic!("expected InvalidHost, got {other:?}"),
    }
}

#[test]
fn a_shape_windows_reads_differently_is_refused_by_every_provider() {
    assert_eq!(REFUSED.len(), 15);
    for &(case, raw, reason) in REFUSED {
        let declared = MountEntry {
            prefix: "/p".to_string(),
            host: Some(raw.to_string()),
            override_env: None,
        };
        let overridden = MountEntry {
            prefix: "/p".to_string(),
            host: Some("assets".to_string()),
            override_env: Some("CELLGOV_TEST_MOUNT_DIR".to_string()),
        };
        let got = [
            ("mount host", mount_refusal(declared, None)),
            ("mount override value", mount_refusal(overridden, Some(raw))),
            ("content host_path", content_refusal(raw)),
        ];
        for (surface, got) in got {
            assert_eq!(got, reason, "{case}: {surface} {raw:?}");
        }
    }
}

#[test]
fn a_posix_shape_windows_reads_the_same_is_accepted() {
    let kept = [
        "/abs/path",
        "./relative",
        "a.b/c",
        "Data/CONSOLE",
        "Data/COM10",
        "Data/con_x.xml",
        "Data/.hidden",
        "trailing/slash/",
        "a//b",
    ];
    for raw in kept {
        assert_eq!(host_shape_refusal(raw), None, "{raw:?}");
    }
}

/// The names Windows reserves in every directory, spelled out here so
/// the provider's own table is not its oracle.
const RESERVED_DEVICE_NAMES: &[&str] = &[
    "CON",
    "PRN",
    "AUX",
    "NUL",
    "CONIN$",
    "CONOUT$",
    "COM0",
    "COM1",
    "COM2",
    "COM3",
    "COM4",
    "COM5",
    "COM6",
    "COM7",
    "COM8",
    "COM9",
    "COM\u{b9}",
    "COM\u{b2}",
    "COM\u{b3}",
    "LPT0",
    "LPT1",
    "LPT2",
    "LPT3",
    "LPT4",
    "LPT5",
    "LPT6",
    "LPT7",
    "LPT8",
    "LPT9",
    "LPT\u{b9}",
    "LPT\u{b2}",
    "LPT\u{b3}",
];

#[test]
fn every_reserved_windows_device_name_is_refused_as_a_segment() {
    assert_eq!(RESERVED_DEVICE_NAMES.len(), 32);
    let unrefused: Vec<&str> = RESERVED_DEVICE_NAMES
        .iter()
        .copied()
        .filter(|name| host_shape_refusal(&format!("Data/{name}")).as_deref() != Some(DEVICE))
        .collect();
    assert!(
        unrefused.is_empty(),
        "reserved device names not refused with the device rule: {unrefused:?}"
    );
}
