//! Every store-mutating entry point refuses a pre-store root.
//!
//! [`super::preflight`] has its own cases beside the detector; these
//! prove each entry point calls it.
//!
//! Each case reaches the refusal before the installer parses its
//! container, so every case passes empty container bytes.

use crate::game_uninstall::{uninstall, UninstallOptions, UninstallScope};
use crate::scratch_dir::{scratch, ScratchDir};

/// Placeholder identity: no case reaches a container, so no case names
/// an installed title.
const SYNTHETIC_TITLE_ID: &str = "TEST00000";

/// No case reaches the teardown, so no option here has an effect.
const PLAIN_UNINSTALL: UninstallOptions = UninstallOptions {
    verify: false,
    keep_rap: false,
    force: false,
};

/// A scratch root that holds the pre-store firmware mount.
fn pre_store_root() -> ScratchDir {
    let dir = scratch();
    std::fs::create_dir_all(dir.join("dev_flash")).expect("create the pre-store mount");
    dir
}

/// A clean scratch root. The paired case for each entry point uses it
/// to show that the layout gate produced the refusal.
fn store_root() -> ScratchDir {
    let dir = scratch();
    std::fs::create_dir_all(crate::store::StoreLayout::new(&*dir).installs_dir())
        .expect("create the records directory");
    dir
}

#[test]
fn uninstall_refuses_a_pre_store_root_before_it_reads_a_record() {
    let dir = pre_store_root();
    let err = uninstall(
        SYNTHETIC_TITLE_ID,
        &dir,
        &UninstallScope::Base,
        PLAIN_UNINSTALL,
    )
    .expect_err("a pre-store root is refused");
    assert!(
        matches!(
            err,
            crate::game_uninstall::GameUninstallError::Store(crate::store::StoreError::PreStore(_))
        ),
        "got {err:?}"
    );
}

#[test]
fn uninstall_on_a_store_root_reaches_the_record_read() {
    let dir = store_root();
    let err = uninstall(
        SYNTHETIC_TITLE_ID,
        &dir,
        &UninstallScope::Base,
        PLAIN_UNINSTALL,
    )
    .expect_err("nothing is installed");
    assert!(
        matches!(
            err,
            crate::game_uninstall::GameUninstallError::NoRecord { .. }
        ),
        "got {err:?}"
    );
}

#[cfg(feature = "decrypt")]
mod installers {
    use std::path::Path;

    use super::{pre_store_root, store_root, ScratchDir};
    use crate::firmware_install::{install_pup, FirmwareInstallError};
    use crate::game_install::{
        install_iso, install_pkg, install_update_pkg, GameInstallError, InstallOptions,
    };
    use crate::store::StoreError;
    use crate::test_support::{synthetic_vault, RecordingReporter};

    /// The point an entry point reached before it returned its error.
    #[derive(Debug, PartialEq, Eq)]
    enum Reached {
        /// The layout gate refused the root.
        PreStore,
        /// The entry point passed the gate and its container parse refused the empty input.
        Parse,
        /// Any other result, with its debug text.
        Other(String),
    }

    /// The root a case runs on.
    #[derive(Debug, Clone, Copy)]
    enum Root {
        /// The pre-store firmware mount (dev_flash) is present.
        PreStore,
        /// The records directory is present.
        Store,
    }

    impl Root {
        fn build(self) -> ScratchDir {
            match self {
                Root::PreStore => pre_store_root(),
                Root::Store => store_root(),
            }
        }
    }

    /// One case: a root, a store-mutating entry point called on empty
    /// container bytes, and the point it must reach.
    type Case = (Root, &'static str, fn(&Path) -> Reached, Reached);

    /// The firmware refusal also requires that no progress phase precedes it.
    fn firmware(root: &Path) -> Reached {
        let reporter = RecordingReporter::default();
        match install_pup(&[], &synthetic_vault(), root, false, &reporter) {
            Err(FirmwareInstallError::Store(StoreError::PreStore(_))) => {
                let phases = reporter.phases();
                if phases.is_empty() {
                    Reached::PreStore
                } else {
                    Reached::Other(format!("PreStore after progress phases {phases:?}"))
                }
            }
            Err(FirmwareInstallError::Pup(_)) => Reached::Parse,
            other => Reached::Other(format!("{other:?}")),
        }
    }

    fn game(result: Result<impl std::fmt::Debug, GameInstallError>) -> Reached {
        match result {
            Err(GameInstallError::Store(StoreError::PreStore(_))) => Reached::PreStore,
            Err(GameInstallError::Pkg(_)) => Reached::Parse,
            other => Reached::Other(format!("{other:?}")),
        }
    }

    fn title(root: &Path) -> Reached {
        game(install_pkg(
            &[],
            None,
            &synthetic_vault(),
            root,
            InstallOptions::default(),
        ))
    }

    fn disc(root: &Path) -> Reached {
        game(install_iso(
            &[],
            &synthetic_vault(),
            root,
            InstallOptions::default(),
        ))
    }

    fn update(root: &Path) -> Reached {
        game(install_update_pkg(
            &[],
            &synthetic_vault(),
            root,
            InstallOptions::default(),
        ))
    }

    /// Every installer refuses a pre-store root before it reads its
    /// container. On a store root the listed installers pass the gate and
    /// reach their container parse. Sorted by root, then entry point.
    const CASES: &[Case] = &[
        (Root::PreStore, "disc install", disc, Reached::PreStore),
        (
            Root::PreStore,
            "firmware install",
            firmware,
            Reached::PreStore,
        ),
        (Root::PreStore, "title install", title, Reached::PreStore),
        (Root::PreStore, "update install", update, Reached::PreStore),
        (Root::Store, "firmware install", firmware, Reached::Parse),
        (Root::Store, "title install", title, Reached::Parse),
    ];

    #[test]
    fn each_installer_reaches_the_layout_gate_or_the_container_parse_by_root() {
        for (root, name, run, expected) in CASES {
            let dir = root.build();
            assert_eq!(
                &run(&dir),
                expected,
                "{root:?} root, {name}: empty container bytes"
            );
        }
    }
}
