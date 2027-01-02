//! The versioned content store keeps firmware and title installs under one VFS root.
//! The [`inventory`] indexes installs from their [`record`] files. Writers use [`lock`]
//! for exclusive access to an entry. Readers use the records without a lock.

pub mod error;
pub mod floor;
pub mod inventory;
pub mod layout;
pub mod lock;
pub mod pre_store;
pub mod record;
pub mod rename;
pub mod replace;
pub mod select;
pub(crate) mod staging;
pub mod verify;

pub use error::StoreError;
pub use floor::{base_system_ver, installed_param_sfo, FloorReadError};
pub use inventory::{
    dir_exists, BaseEntry, FirmwareEntry, InventoryError, StoreInventory, TitleEntry, UpdateEntry,
};
pub use layout::{
    components_under, hdd0_exdata_dir, record_rel_path, staging_sibling, tombstone_sibling,
    Artifact, ArtifactKind, HiddenSiblingError, StoreKeyError, StoreLayout, StorePathError,
    TitleId, TitleTree, VersionKey, BASE_GAME_VER, CORE_OS_DIR, DEFAULT_VFS_ROOT,
};
pub use lock::{lock_artifact, lock_firmware_staging, StoreLock, StoreLockError};
pub use pre_store::{preflight, PreStoreArtifact, PreStoreError, PreStoreResidue};
pub use record::{
    stored_kernel, ArtifactRecord, CoreOsFileRecord, CoreOsRecord, InstallRecord,
    InstallRecordParseError, KernelAbsence, KernelRecord, RapRecord, RecordLoadError, SourceRecord,
    TitleRecord, DISC_DISTRIBUTION, INSTALL_RECORD_FORMAT_VERSION, PSN_HDD_DISTRIBUTION,
};
pub use rename::{rename_with_retry, RenameRefused};
pub use replace::{
    old_text_path, refuse_kept_old_texts, replace_files, FileChange, ReplaceFilesError,
};
pub use select::render_installed;
pub use verify::{verify_record_tree, Divergence, DivergenceKind, VerifyReadError, VerifyReport};
