use std::path::PathBuf;

use super::*;
use crate::firmware_install::FirmwareInstallError;
use crate::firmware_uninstall::FirmwareUninstallError;
use crate::game_install::GameInstallError;
use crate::game_uninstall::GameUninstallError;
use crate::store::layout::VersionKey;

fn io_failure() -> StoreError {
    StoreError::Io {
        op: "remove",
        path: PathBuf::from("store/entry"),
        source: std::io::Error::other("held open"),
    }
}

fn key_failure() -> StoreError {
    StoreError::from(VersionKey::new("../4.91").expect_err("a dot-dot key is refused"))
}

/// Display and the first `source()` link of `error`, as text.
fn chain(error: &dyn std::error::Error) -> (String, Option<String>) {
    (error.to_string(), error.source().map(ToString::to_string))
}

#[test]
fn an_io_failure_prints_the_operation_path_and_cause_from_every_command() {
    let expected = (
        "remove store/entry: held open".to_string(),
        Some("held open".to_string()),
    );
    assert_eq!(chain(&io_failure()), expected);
    assert_eq!(chain(&FirmwareInstallError::from(io_failure())), expected);
    assert_eq!(chain(&GameInstallError::from(io_failure())), expected);
    assert_eq!(chain(&FirmwareUninstallError::from(io_failure())), expected);
    assert_eq!(chain(&GameUninstallError::from(io_failure())), expected);
}

#[test]
fn a_store_key_failure_keeps_its_prefix_and_its_source_from_both_installers() {
    let (display, source) = chain(&key_failure());
    assert!(display.starts_with("store key: "), "{display}");
    let inner = source.expect("the key refusal is the source");
    assert_eq!(display, format!("store key: {inner}"));
    assert_eq!(
        chain(&FirmwareInstallError::from(key_failure())),
        (display.clone(), Some(inner.clone()))
    );
    assert_eq!(
        chain(&GameInstallError::from(key_failure())),
        (display, Some(inner))
    );
}
