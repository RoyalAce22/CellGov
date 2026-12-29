//! A mount of a generated volume by the installed LV2 kernel, whose reads of
//! the volume the test sees.
#![cfg(feature = "installed-firmware-tests")]

use std::path::Path;
use std::sync::Mutex;

use cellgov_boot::kernel::KernelRun;
use cellgov_install::keys::KeyVault;
use cellgov_install::self_image::{into_plaintext_elf, KeyPolicy};
use cellgov_install::store::DEFAULT_VFS_ROOT;
use cellgov_lv1::{SectorSource, SectorSourceError};
use cellgov_testkit::paths::workspace_root;

/// A volume that keeps the first sector and the sector count of each read,
/// in order.
#[derive(Debug)]
pub struct RecordedVolume<S> {
    volume: S,
    /// A [`SectorSource`] is `Sync` and `read` takes `&self`, so a lock guards the list.
    reads: Mutex<Vec<(u64, usize)>>,
}

impl<S> RecordedVolume<S> {
    /// `volume` with no read.
    pub fn new(volume: S) -> Self {
        Self {
            volume,
            reads: Mutex::default(),
        }
    }

    /// The first sector and the sector count of each read so far.
    pub fn reads(&self) -> Vec<(u64, usize)> {
        self.reads.lock().expect("the lock of the reads").clone()
    }
}

impl<S: SectorSource> SectorSource for RecordedVolume<S> {
    fn identity(&self) -> [u8; 32] {
        self.volume.identity()
    }

    fn read(&self, start: u64, sectors: &mut [u8]) -> Result<(), SectorSourceError> {
        let mut reads = self.reads.lock().expect("the lock of the reads");
        reads.push((start, sectors.len() / 512));
        self.volume.read(start, sectors)
    }
}

/// The kernel of the firmware entry that holds the `dev_flash` tree `tree`.
///
/// # Panics
///
/// Panics if the entry has no kernel that the installed keys open.
pub fn kernel_elf(tree: &Path) -> Vec<u8> {
    let store = workspace_root().join(DEFAULT_VFS_ROOT);
    let vault = KeyVault::load_for_vfs(&store).unwrap_or_else(|e| panic!("the keys: {e}"));
    let kernel = tree.with_file_name("core_os").join("lv2_kernel.self");
    let raw = std::fs::read(&kernel).unwrap_or_else(|e| panic!("{}: {e}", kernel.display()));
    into_plaintext_elf(raw, &vault, KeyPolicy::AppOnly)
        .unwrap_or_else(|e| panic!("decrypt {}: {e}", kernel.display()))
}

/// Puts `new` over the bytes `old` at the address `address` of `elf`, whose
/// first program header holds the address.
///
/// # Panics
///
/// Panics if the address does not hold `old`.
pub fn patch<const N: usize>(elf: &mut [u8], address: u64, old: [u8; N], new: [u8; N]) {
    // The first program header follows the ELF header.
    let field = |at: usize| u64::from_be_bytes(elf[at..at + 8].try_into().expect("8 bytes"));
    let (offset, start) = (field(0x48), field(0x50));
    let at = usize::try_from(address - start + offset).expect("an offset in the file");
    assert_eq!(elf[at..at + N], old, "{address:#x}");
    elf[at..at + N].copy_from_slice(&new);
}

/// What the kernel printed after its own mount of `/dev_flash`.
pub fn mount_results(run: &KernelRun) -> Vec<String> {
    String::from_utf8_lossy(&run.console)
        .lines()
        .filter_map(|line| line.split_once("mounting the flash file system : "))
        .map(|(_, result)| result.to_owned())
        .collect()
}
