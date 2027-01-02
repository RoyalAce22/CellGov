//! The documents `--format json` emits, and the store paths they name.
//!
//! These documents are an API: field names are stable, and every
//! document carries [`STORE_FORMAT_VERSION`].

use std::path::Path;

use cellgov_install::store::components_under;
use serde::Serialize;

/// Schema version every read command's JSON document carries.
///
/// Bump it only for a change a reader of the previous version could not
/// survive; a new field is additive and leaves it alone.
pub(crate) const STORE_FORMAT_VERSION: u32 = 3;

/// A path as a document names it: relative to the store root and
/// `/`-separated, the form an install record's `store_path` takes.
///
/// A path outside the root keeps its own spelling, because rendering it
/// relative would name a different file.
pub(crate) fn store_rel(root: &Path, path: &Path) -> String {
    components_under(root, path).map_or_else(
        || path.display().to_string(),
        |parts| {
            parts
                .iter()
                .map(|part| part.to_string_lossy())
                .collect::<Vec<_>>()
                .join("/")
        },
    )
}

/// One installed firmware version.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct FirmwareDoc {
    /// The version key the entry is filed under.
    pub version: String,
    /// The directory the store files this version under.
    pub entry_dir: String,
    /// The install record describing it, absent when the version key is
    /// not a store directory name and so names no record path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record: Option<String>,
    /// SHA-256 over the PUP it was installed from.
    pub pup_sha256: String,
    /// PUP-header `image_version`, from the tree's `firmware.toml`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_version: Option<String>,
    /// Modules the tree's `firmware.toml` covers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modules: Option<usize>,
    /// Why the tree's `firmware.toml` did not load, when it did not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manifest_error: Option<String>,
    /// What the entry holds out of the CoreOS package. Absent when the
    /// install record predates the block.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub core_os: Option<CoreOsDoc>,
}

/// One firmware entry's CoreOS block: the stored kernel or why there is
/// none, and the file table the package held.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct CoreOsDoc {
    /// The kernel stored beside `dev_flash/`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kernel: Option<KernelDoc>,
    /// Why the install stored no kernel, when it stored none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub omission: Option<String>,
    /// Every file the package's table named, in table order; empty when
    /// the install could not read the table.
    pub files: Vec<CoreOsFileDoc>,
}

/// The stored LV2 kernel.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct KernelDoc {
    /// Entry-relative path of the file, SCE-wrapped as shipped.
    pub path: String,
    /// SHA-256 over the bytes as stored, still SCE-wrapped.
    pub stored_sha256: String,
}

/// One file the CoreOS package's table named.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct CoreOsFileDoc {
    /// The name the table spells.
    pub name: String,
    /// Byte length the table declares.
    pub size: u64,
}

/// The command that writes a `[core_os]` block into an installed
/// firmware entry, as one literal the not-recorded texts share.
///
/// The hint names the source PUP because a kernel-only install refuses
/// a PUP whose SHA-256 differs from the one the record holds.
macro_rules! kernel_only_hint {
    () => {
        concat!(
            "add it with `cellgov firmware install <PUP> --kernel-only`, giving the PUP ",
            "this entry was installed from, whose sha256 `cellgov firmware show <VERSION>` prints"
        )
    };
}

/// Why a firmware entry whose record predates the `[core_os]` block
/// holds no kernel, as one literal both constants below spell.
macro_rules! kernel_not_recorded_reason {
    () => {
        concat!(
            "installed before the kernel was kept; ",
            kernel_only_hint!()
        )
    };
}

/// Why a firmware entry whose record predates the `[core_os]` block
/// holds no kernel, where the report already says "not unpacked".
#[cfg_attr(
    not(feature = "decrypt"),
    allow(dead_code, reason = "only `firmware kernels` prints the bare reason")
)]
pub(crate) const KERNEL_NOT_RECORDED_REASON: &str = kernel_not_recorded_reason!();

/// What a human report prints for a firmware entry whose record
/// predates the `[core_os]` block.
pub(crate) const KERNEL_NOT_RECORDED: &str =
    concat!("not unpacked (", kernel_not_recorded_reason!(), ")");

/// What a verify report prints for the hypervisor of a firmware entry
/// whose record predates the `[core_os]` block.
pub(crate) const HYPERVISOR_NOT_RECORDED: &str = concat!(
    "not unpacked (installed before the hypervisor was kept; ",
    kernel_only_hint!(),
    ")"
);

/// What a human report prints for a base whose PARAM.SFO named no
/// version. A boot summary's game identity prints the same words for
/// that tree.
pub(crate) const NO_VERSION_KEY: &str = "no version key";

/// What a record line reads when the key names no record path.
pub(crate) const NO_RECORD: &str = "-- (the key is not a store directory name)";

/// A version as a human report prints it: under the key that named
/// it, the way a boot summary's game identity prints one.
///
/// An empty version prints [`NO_VERSION_KEY`] so it does not read as a
/// blank cell.
fn version_label(version: &str, key: Option<&str>) -> String {
    match key {
        _ if version.is_empty() => NO_VERSION_KEY.to_string(),
        Some(key) => format!("{key} {version}"),
        None => version.to_string(),
    }
}

/// A title's base install.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct BaseDoc {
    /// The version the record names the base by, verbatim: PARAM.SFO
    /// `APP_VER`, or `VERSION` when the tree's table carries no
    /// `APP_VER`. A base install accepts a table that names neither and
    /// records the empty string, so this can be `""`.
    pub version: String,
    /// Which PARAM.SFO key named [`Self::version`], spelled as a boot
    /// summary's game identity spells it: `app_ver` or `sfo_version`.
    ///
    /// The key is absent when:
    ///
    /// - the table names no version;
    /// - the tree's table did not confirm the record
    ///   ([`Self::param_sfo_error`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version_key: Option<String>,
    /// Why the tree's PARAM.SFO did not confirm [`Self::version`], when
    /// it did not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub param_sfo_error: Option<String>,
    /// The install tree, as a store path.
    pub dir: String,
    /// Which tree the base holds: `game` or `disc`.
    pub tree: String,
    /// Install distribution tag.
    pub distribution: String,
    /// SHA-256 over the container it was installed from.
    pub source_sha256: String,
    /// PARAM.SFO `PS3_SYSTEM_VER` as the record holds it: the lowest
    /// system software the title says it runs on. Absent when the table
    /// declared none or the record predates the field.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_ver: Option<String>,
    /// Version key of the system software the disc shipped in
    /// `PS3_UPDATE/`, which the disc install registered as a firmware
    /// entry. Absent under the conditions [`BaseEntry::shipped_firmware`]
    /// lists.
    ///
    /// [`BaseEntry::shipped_firmware`]: cellgov_install::store::inventory::BaseEntry::shipped_firmware
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shipped_firmware: Option<String>,
    /// The install record describing it, absent when the title id is
    /// not a store directory name and so names no record path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record: Option<String>,
}

impl BaseDoc {
    /// The version as a human report prints it; see [`version_label`].
    pub(crate) fn version_label(&self) -> String {
        version_label(&self.version, self.version_key.as_deref())
    }
}

/// One installed update version.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct UpdateDoc {
    /// The store key, verbatim from the update PKG's PARAM.SFO:
    /// `APP_VER`, or `VERSION` when the table carries no `APP_VER`.
    pub version: String,
    /// Which PARAM.SFO key named [`Self::version`]; see
    /// [`BaseDoc::version_key`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version_key: Option<String>,
    /// Why the tree's PARAM.SFO did not confirm [`Self::version`], when
    /// it did not; see [`BaseDoc::param_sfo_error`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub param_sfo_error: Option<String>,
    /// The `dev_hdd0/game` tree this update installs.
    pub dir: String,
    /// SHA-256 over the update PKG.
    pub source_sha256: String,
    /// Lowest firmware the publishing metadata declared.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_system_ver: Option<String>,
    /// PARAM.SFO `PS3_SYSTEM_VER` as the record holds it; see
    /// [`BaseDoc::system_ver`]. Distinct from [`Self::min_system_ver`],
    /// the publisher's claim.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_ver: Option<String>,
    /// The install record describing it, absent when the title id or
    /// version key is not a store directory name and so names no record
    /// path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record: Option<String>,
}

impl UpdateDoc {
    /// The version as a human report prints it; see [`version_label`].
    pub(crate) fn version_label(&self) -> String {
        version_label(&self.version, self.version_key.as_deref())
    }
}

/// One cell of a title's declared matrix, and whether it has an anchor.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct AnchorDoc {
    /// Firmware version key of the cell.
    pub fw: String,
    /// `base` or an update version key; absent for a title shipped
    /// inside the firmware.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game_ver: Option<String>,
    /// What the registry declares the cell to show.
    pub expect: String,
    /// True on the cell the generated documents render: the firmware
    /// the title's own PARAM.SFO asks for, times its base install.
    /// False on every cell of a title shipped inside the firmware.
    pub reference: bool,
    /// Whether a `boot_summary.json` is committed for the cell.
    pub recorded: bool,
    /// Whether both the cell's firmware and its game version are
    /// installed, so the cell can be booted here.
    pub installed: bool,
}

/// Everything the store and the registry hold about one title.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct TitleDoc {
    /// The store key, and the guest directory name.
    pub title_id: String,
    /// Registry short name, absent when no `title_manifests/*.toml`
    /// names this title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub short_name: Option<String>,
    /// Registry display name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// The base install; absent for a title whose updates outlived it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base: Option<BaseDoc>,
    /// Whether the registry declares this title as one shipped inside
    /// the firmware image, which has no game-version axis of its own.
    pub ships_in_firmware: bool,
    /// Installed updates, ascending by version key.
    pub updates: Vec<UpdateDoc>,
    /// The registry's declared cells for this title.
    pub anchors: Vec<AnchorDoc>,
}

/// `firmware list` and `firmware show`.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct FirmwareListDoc {
    /// See [`STORE_FORMAT_VERSION`].
    pub format_version: u32,
    /// The store root the entries were read under.
    pub store: String,
    /// See [`super::collect::StoreView::store_moved`].
    pub store_moved: bool,
    /// The installed versions, ascending.
    pub firmware: Vec<FirmwareDoc>,
}

/// `title list` and `title show`.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct TitleListDoc {
    /// See [`STORE_FORMAT_VERSION`].
    pub format_version: u32,
    /// The store root the entries were read under.
    pub store: String,
    /// See [`super::collect::StoreView::store_moved`].
    pub store_moved: bool,
    /// The installed titles, ascending by title id.
    pub titles: Vec<TitleDoc>,
}

/// `status`.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct StatusDoc {
    /// See [`STORE_FORMAT_VERSION`].
    pub format_version: u32,
    /// The store root the entries were read under.
    pub store: String,
    /// See [`super::collect::StoreView::store_moved`].
    pub store_moved: bool,
    /// Bytes the store holds, summed over its entry trees; a floor when
    /// [`Self::unreadable_paths`] is non-zero.
    pub store_bytes: u64,
    /// Paths under the store the size walk could not read.
    pub unreadable_paths: usize,
    /// The installed firmware versions, ascending.
    pub firmware: Vec<FirmwareDoc>,
    /// The installed titles, ascending by title id.
    pub titles: Vec<TitleDoc>,
}

/// One artefact a verification found did not match.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct DivergenceDoc {
    /// The artefact, as a store path.
    pub path: String,
    /// `missing`, `modified`, or `no-image`.
    pub kind: String,
    /// The hash the record holds, where there is one to compare.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    /// The hash found on disk, absent when nothing could be hashed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub found: Option<String>,
    /// Why no image came out of the file, for a `no-image` divergence.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// One entry a verification pass examined.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct VerifiedEntryDoc {
    /// Which entry this was: a firmware version, `base`, or an update
    /// version key.
    pub entry: String,
    /// Recorded artefacts whose hash matched.
    pub matched: usize,
    /// The artefacts that did not, in record order.
    pub divergences: Vec<DivergenceDoc>,
    /// Why the pass checked no kernel for a firmware entry: the entry
    /// stores none. Absent for a title entry, and for a firmware entry
    /// whose kernel the pass checked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kernel_omission: Option<String>,
    /// Why the pass checked no hypervisor for a firmware entry: the
    /// entry stores none. Absent for a title entry, and for a firmware
    /// entry whose hypervisor the pass checked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hypervisor_omission: Option<String>,
}

/// `firmware verify` and `title verify`.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct VerifyDoc {
    /// See [`STORE_FORMAT_VERSION`].
    pub format_version: u32,
    /// The store root the entries were read under.
    pub store: String,
    /// See [`super::collect::StoreView::store_moved`].
    pub store_moved: bool,
    /// What was verified: a firmware version key, or a title id.
    pub subject: String,
    /// One report per entry the pass covered.
    pub entries: Vec<VerifiedEntryDoc>,
    /// Whether every entry matched.
    pub clean: bool,
}

impl VerifyDoc {
    /// Artefacts that did not match, over every entry.
    pub(crate) fn diverged(&self) -> usize {
        self.entries.iter().map(|e| e.divergences.len()).sum()
    }

    /// Artefacts that matched, over every entry.
    pub(crate) fn matched(&self) -> usize {
        self.entries.iter().map(|e| e.matched).sum()
    }
}

/// One archive PUP row found in or missing from the input directory.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct PupEntryDoc {
    /// Firmware version the row names.
    pub fw: String,
    /// Expected SHA-256 over the PUP file bytes.
    pub pup_sha256: String,
    /// Expected PUP file length.
    pub size_bytes: u64,
    /// Expected PUP-header image version.
    pub image_version: String,
    /// PUP-directory-relative file path, for a present row.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// One PUP-set or installed-identity mismatch.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct PupMismatchDoc {
    /// File or installed entry that disagreed.
    pub subject: String,
    /// Which comparison disagreed.
    pub kind: String,
    /// Firmware version read from the file or installed entry.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fw: Option<String>,
    /// Accepted values from the archive.
    pub expected: Vec<String>,
    /// Value the verifier found.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub found: Option<String>,
    /// Why the file could not identify itself as a PUP.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// `firmware verify-pups`.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct PupVerifyDoc {
    /// See [`STORE_FORMAT_VERSION`].
    pub format_version: u32,
    /// PUP directory the command read.
    pub pup_directory: String,
    /// Archive rows whose file and metadata matched.
    pub present: Vec<PupEntryDoc>,
    /// Archive rows with no matching file.
    pub missing: Vec<PupEntryDoc>,
    /// PUP files or installed identities that disagreed with the archive.
    pub mismatched: Vec<PupMismatchDoc>,
    /// Installed entries checked with the existing firmware verifier.
    pub installed: Vec<VerifiedEntryDoc>,
    /// Whether every PUP and installed check matched.
    pub clean: bool,
}

/// One installed firmware version's row of `firmware kernels`.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct KernelCoverageEntryDoc {
    /// The version key the entry is filed under.
    pub version: String,
    /// `decrypted`, `no_key`, `not_installed`, `not_unpacked`,
    /// `unreadable`, or `failed`.
    pub state: String,
    /// What the state rests on: the key the vault lacks, why the
    /// install stored no kernel, or the refusal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// The firmware version the kernel's own readable header names.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kernel_version: Option<String>,
    /// Plaintext ELF length, for a decrypted kernel.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elf_bytes: Option<usize>,
    /// SHA-256 over the plaintext ELF, for a decrypted kernel.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elf_sha256: Option<String>,
}

/// `firmware kernels`.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct KernelCoverageDoc {
    /// See [`STORE_FORMAT_VERSION`].
    pub format_version: u32,
    /// The store root the entries were read under.
    pub store: String,
    /// See [`super::collect::StoreView::store_moved`].
    pub store_moved: bool,
    /// The vault the run decrypted with.
    pub vault: String,
    /// One row per archive firmware version, in archive order. Installed
    /// versions absent from the archive follow in version order.
    pub entries: Vec<KernelCoverageEntryDoc>,
}

impl KernelCoverageDoc {
    /// How many entries carry `state`.
    #[cfg(feature = "decrypt")]
    pub(crate) fn count(&self, state: &str) -> usize {
        self.entries.iter().filter(|e| e.state == state).count()
    }
}

#[cfg(test)]
#[path = "tests/model_tests.rs"]
mod tests;
