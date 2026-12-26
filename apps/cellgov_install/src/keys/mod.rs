//! Loads operator-supplied key material from a file or directory. Use
//! [`KeyVault::load`] for path selection and [`KeyVault::to_toml`] for the normalized format.
//! The loader records rejected inputs with a reason.

mod error;
mod hex;
mod installed;
mod loader;
mod lv2_version;
mod names;
mod schema;
mod types;
mod vault;

pub use error::{HexError, KeyVaultError, TomlRefusal};
pub use hex::decode_hex;
pub use installed::{import_into, remove_installed, ImportOutcome, KeyImportError, KeyRemoveError};
pub use lv2_version::{version_label, Lv2Versions};
pub use types::{CryptoMaterial, IgnoreReason, Ignored, Provenance, SelfClass, SelfKey, Slot};
pub use vault::{installed_keys_dir, KeyVault, ENV_KEYS, INSTALLED_KEYS_FILE};

#[cfg(test)]
#[path = "tests/keys_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/refusal_text_tests.rs"]
mod refusal_text_tests;

#[cfg(test)]
#[path = "tests/lv2_keys_tests.rs"]
mod lv2_keys_tests;

#[cfg(test)]
#[path = "tests/lv1_keys_tests.rs"]
mod lv1_keys_tests;
