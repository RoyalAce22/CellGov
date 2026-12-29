//! The content of a directory of a UFS2 volume.

/// The bytes of one part of a directory. No entry crosses the end of a part.
pub const DIRECTORY_BLOCK_BYTES: usize = 512;

/// The most bytes of a name.
pub const NAME_LIMIT: usize = 255;

/// The bytes of an entry before its name.
const HEAD_BYTES: usize = 8;

/// What a directory entry names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    /// `DT_DIR`.
    Directory = 4,
    /// `DT_REG`.
    File = 8,
}

/// One entry of a directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirectoryEntry<'a> {
    /// The number of the inode.
    pub inode: u32,
    /// What the inode is.
    pub kind: EntryKind,
    /// The name, of 1 to [`NAME_LIMIT`] bytes.
    pub name: &'a [u8],
}

impl DirectoryEntry<'_> {
    /// The bytes that the entry needs: its name has at least one 0 after it,
    /// up to a multiple of 4.
    fn bytes(&self) -> usize {
        (HEAD_BYTES + self.name.len() + 1).next_multiple_of(4)
    }
}

/// The bytes of a directory with `entries`, in their order.
///
/// The length of the last entry of each part runs to the end of the part.
/// Zeros fill the space after each name.
///
/// # Panics
///
/// Panics if a name has more than [`NAME_LIMIT`] bytes.
pub fn directory_bytes(entries: &[DirectoryEntry<'_>]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut last = 0;
    for entry in entries {
        let used = bytes.len() % DIRECTORY_BLOCK_BYTES;
        if used != 0 && used + entry.bytes() > DIRECTORY_BLOCK_BYTES {
            end_part(&mut bytes, last);
        }
        last = bytes.len();
        let name_bytes = u8::try_from(entry.name.len()).expect("a name of at most 255 bytes");
        bytes.extend(entry.inode.to_be_bytes());
        bytes.extend((entry.bytes() as u16).to_be_bytes());
        bytes.extend([entry.kind as u8, name_bytes]);
        bytes.extend(entry.name);
        bytes.resize(last + entry.bytes(), 0);
    }
    if bytes.len() % DIRECTORY_BLOCK_BYTES != 0 {
        end_part(&mut bytes, last);
    }
    bytes
}

/// Ends the part of `bytes` whose last entry is at `last`.
fn end_part(bytes: &mut Vec<u8>, last: usize) {
    bytes.resize(bytes.len().next_multiple_of(DIRECTORY_BLOCK_BYTES), 0);
    let length = (bytes.len() - last) as u16;
    super::put(bytes, last + 4, &length.to_be_bytes());
}

#[cfg(test)]
#[path = "tests/directory_tests.rs"]
mod tests;
