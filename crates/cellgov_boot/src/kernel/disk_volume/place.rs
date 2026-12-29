//! The inode and the blocks of each file and directory of a tree.
//!
//! The order:
//! - The names of each directory are in the order of their bytes.
//! - The names of a directory take the next free inodes, in their order. The
//!   names of its own directories follow, one directory after the other.
//! - A directory takes the next free blocks for its entries. Then each of its
//!   names takes blocks, a directory with all that is below it.
//! - Each directory and each file with content starts a block. An indirect
//!   block comes before the first block that it names.

use cellgov_ps3_abi::format::fat::SECTOR_BYTES;
use cellgov_ps3_abi::format::ufs::{
    directory_bytes, DirectoryEntry, EntryKind, Inode, BLOCK_BYTES, BLOCK_FRAGMENTS, DIRECT_BLOCKS,
    FRAGMENT_BYTES, INDIRECT_LEVELS, MODE_DIRECTORY, MODE_FILE, NAME_LIMIT, POINTERS_PER_BLOCK,
    ROOT_INODE,
};

use super::geometry::{Geometry, FRAGMENT_SECTORS};
use super::DiskVolumeError;
use crate::kernel::host_tree::{join, Node, NodeKind};

/// The access bits of each file and directory: each user reads, writes and
/// executes it. CellGov declares them.
const ACCESS: u16 = 0o777;

/// The most blocks of a file that the volume holds: those that an inode
/// names itself and through one and two levels of indirect blocks.
const FILE_BLOCKS: u64 =
    (DIRECT_BLOCKS + POINTERS_PER_BLOCK + POINTERS_PER_BLOCK * POINTERS_PER_BLOCK) as u64;

/// The most entries that name one inode: the count is a signed number of 16
/// bits. A directory has its own two, and one in each directory it holds.
const LINK_LIMIT: u16 = i16::MAX as u16;

/// What the volume holds of a tree.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Placed {
    /// The inodes from the inode 0. The inodes 0 and 1 are not in use.
    pub inodes: Vec<Inode>,
    /// The runs of blocks, ascending.
    pub runs: Vec<Run>,
    /// The path and the size of each file with content, in the order of
    /// their blocks.
    pub files: Vec<(String, u64)>,
}

/// Blocks that follow each other inside one cylinder group and hold one
/// file or one part of the volume's own data.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Run {
    /// The first fragment.
    pub first: u64,
    /// The fragments in use. The last block can have free ones.
    pub fragments: u64,
    /// What the run holds.
    pub content: RunContent,
}

/// What a [`Run`] holds.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum RunContent {
    /// These bytes, with zeros up to the end of the last block.
    Bytes(Vec<u8>),
    /// Blocks of a file.
    File {
        /// The index in [`Placed::files`].
        file: usize,
        /// The first block, counted from the start of the file.
        block: u64,
        /// The index of the first block among the blocks of all files.
        digest: usize,
    },
}

/// Places the tree of `nodes` in the volume of `geometry`.
///
/// # Errors
///
/// Returns a [`DiskVolumeError`] in these cases:
/// - a name has more than [`NAME_LIMIT`] bytes;
/// - a directory holds more directories than its inode can count;
/// - a file has more than [`FILE_BLOCKS`] blocks;
/// - the volume has no inode or no block left.
pub(super) fn place(nodes: &[Node], geometry: Geometry) -> Result<Placed, DiskVolumeError> {
    let unused = Inode {
        mode: 0,
        links: 0,
        size: 0,
        sectors: 0,
        direct: [0; DIRECT_BLOCKS],
        indirect: [0; INDIRECT_LEVELS],
    };
    let mut placer = Placer {
        geometry,
        next: 0,
        file_blocks: 0,
        unused,
        placed: Placed {
            inodes: vec![unused; ROOT_INODE as usize + 1],
            runs: Vec::new(),
            files: Vec::new(),
        },
    };
    placer.directory(nodes, "", ROOT_INODE, ROOT_INODE)?;
    let mut placed = placer.placed;
    placed.runs.sort_by_key(|run| run.first);
    Ok(placed)
}

struct Placer {
    geometry: Geometry,
    /// The first fragment after the last block in use.
    next: u64,
    /// The blocks of all files so far.
    file_blocks: usize,
    unused: Inode,
    placed: Placed,
}

impl Placer {
    /// Places the directory `path` with the names `nodes` and all that is
    /// below it. Its inode is `own`, and `parent` is that of its parent.
    fn directory(
        &mut self,
        nodes: &[Node],
        path: &str,
        own: u32,
        parent: u32,
    ) -> Result<(), DiskVolumeError> {
        let mut nodes: Vec<&Node> = nodes.iter().collect();
        nodes.sort_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes()));
        let mut entries = vec![
            DirectoryEntry {
                inode: own,
                kind: EntryKind::Directory,
                name: b".",
            },
            DirectoryEntry {
                inode: parent,
                kind: EntryKind::Directory,
                name: b"..",
            },
        ];
        let mut links = 2;
        for node in &nodes {
            let inside = join(path, &node.name);
            if node.name.len() > NAME_LIMIT {
                return Err(DiskVolumeError::LongName {
                    path: inside,
                    bytes: node.name.len(),
                    limit: NAME_LIMIT,
                });
            }
            let kind = match node.kind {
                NodeKind::File(_) => EntryKind::File,
                NodeKind::Directory(_) => EntryKind::Directory,
            };
            if kind == EntryKind::Directory {
                if links == LINK_LIMIT {
                    return Err(DiskVolumeError::Links {
                        path: path.to_owned(),
                        limit: LINK_LIMIT - 2,
                    });
                }
                links += 1;
            }
            entries.push(DirectoryEntry {
                inode: self.take_inode(&inside)?,
                kind,
                name: node.name.as_bytes(),
            });
        }
        let content = directory_bytes(&entries);
        let blocks = self.content(path, content.len() as u64)?;
        let chunks = content.chunks(BLOCK_BYTES);
        for ((block, fragments), bytes) in blocks.with_fragments().zip(chunks) {
            self.placed.runs.push(Run {
                first: block,
                fragments,
                content: RunContent::Bytes(bytes.to_vec()),
            });
        }
        self.placed.inodes[own as usize] = Inode {
            mode: MODE_DIRECTORY | ACCESS,
            links,
            size: content.len() as u64,
            ..blocks.inode
        };
        // The first two entries are the directory itself and its parent.
        for (node, entry) in nodes.into_iter().zip(&entries[2..]) {
            let inside = join(path, &node.name);
            match &node.kind {
                NodeKind::File(size) => self.file(&inside, *size, entry.inode)?,
                NodeKind::Directory(nodes) => self.directory(nodes, &inside, entry.inode, own)?,
            }
        }
        Ok(())
    }

    /// Places the file `path` of `size` bytes, whose inode is `own`.
    fn file(&mut self, path: &str, size: u64, own: u32) -> Result<(), DiskVolumeError> {
        let blocks = self.content(path, size)?;
        let file = self.placed.files.len();
        for (index, (block, fragments)) in blocks.with_fragments().enumerate() {
            let digest = self.file_blocks + index;
            let continues = index > 0 && block % self.geometry.group_fragments != 0;
            match self.placed.runs.last_mut() {
                Some(run) if continues && run.first + run.fragments == block => {
                    run.fragments += fragments;
                }
                _ => self.placed.runs.push(Run {
                    first: block,
                    fragments,
                    content: RunContent::File {
                        file,
                        block: index as u64,
                        digest,
                    },
                }),
            }
        }
        self.file_blocks += blocks.data.len();
        if size > 0 {
            self.placed.files.push((path.to_owned(), size));
        }
        self.placed.inodes[own as usize] = Inode {
            mode: MODE_FILE | ACCESS,
            links: 1,
            size,
            ..blocks.inode
        };
        Ok(())
    }

    fn take_inode(&mut self, path: &str) -> Result<u32, DiskVolumeError> {
        let inode = self.placed.inodes.len();
        if inode as u64 >= self.geometry.inodes() {
            return Err(DiskVolumeError::Full {
                path: path.to_owned(),
            });
        }
        self.placed.inodes.push(self.unused);
        Ok(inode as u32)
    }

    fn take_block(&mut self, path: &str) -> Result<u64, DiskVolumeError> {
        let block =
            self.geometry
                .data_block_from(self.next)
                .ok_or_else(|| DiskVolumeError::Full {
                    path: path.to_owned(),
                })?;
        self.next = block + BLOCK_FRAGMENTS;
        Ok(block)
    }

    /// Takes the blocks of the `size` bytes of `path`, and adds the runs of
    /// their indirect blocks.
    fn content(&mut self, path: &str, size: u64) -> Result<Blocks, DiskVolumeError> {
        let count = size.div_ceil(BLOCK_BYTES as u64);
        if count > FILE_BLOCKS {
            return Err(DiskVolumeError::FileSize {
                path: path.to_owned(),
                size,
                limit: FILE_BLOCKS * BLOCK_BYTES as u64,
            });
        }
        let mut inode = self.unused;
        let mut data = Vec::new();
        // Each indirect block with its pointers.
        let mut single: Vec<(u64, Vec<u64>)> = Vec::new();
        let mut double: Option<(u64, Vec<u64>)> = None;
        for index in 0..count {
            let Some(indirect) = index.checked_sub(DIRECT_BLOCKS as u64) else {
                let block = self.take_block(path)?;
                inode.direct[index as usize] = block;
                data.push(block);
                continue;
            };
            if indirect % POINTERS_PER_BLOCK as u64 == 0 {
                if indirect == POINTERS_PER_BLOCK as u64 {
                    let block = self.take_block(path)?;
                    inode.indirect[1] = block;
                    double = Some((block, Vec::new()));
                }
                let block = self.take_block(path)?;
                match &mut double {
                    Some((_, pointers)) => pointers.push(block),
                    None => inode.indirect[0] = block,
                }
                single.push((block, Vec::new()));
            }
            let block = self.take_block(path)?;
            if let Some((_, pointers)) = single.last_mut() {
                pointers.push(block);
            }
            data.push(block);
        }
        let last_fragments = if count > DIRECT_BLOCKS as u64 {
            BLOCK_FRAGMENTS
        } else {
            let full = count.saturating_sub(1) * BLOCK_BYTES as u64;
            (size - full).div_ceil(FRAGMENT_BYTES as u64)
        };
        let mut fragments = count.saturating_sub(1) * BLOCK_FRAGMENTS + last_fragments;
        for (first, pointers) in single.into_iter().chain(double) {
            fragments += BLOCK_FRAGMENTS;
            self.placed.runs.push(Run {
                first,
                fragments: BLOCK_FRAGMENTS,
                content: RunContent::Bytes(
                    pointers
                        .iter()
                        .flat_map(|block| block.to_be_bytes())
                        .collect(),
                ),
            });
        }
        inode.sectors = fragments * FRAGMENT_SECTORS;
        Ok(Blocks {
            inode,
            data,
            last_fragments,
        })
    }
}

/// The blocks that [`Placer::content`] took.
struct Blocks {
    /// The inode with its pointers and its sectors.
    inode: Inode,
    /// The first fragment of each block of the content, in order.
    data: Vec<u64>,
    /// The fragments in use of the last block. A content that needs an
    /// indirect block has only full blocks.
    last_fragments: u64,
}

impl Blocks {
    /// The first fragment and the fragments in use of each block of the
    /// content, in order.
    fn with_fragments(&self) -> impl Iterator<Item = (u64, u64)> + '_ {
        let last = self.data.len().saturating_sub(1);
        self.data.iter().enumerate().map(move |(index, &block)| {
            let fragments = if index == last {
                self.last_fragments
            } else {
                BLOCK_FRAGMENTS
            };
            (block, fragments)
        })
    }
}

const _: () = assert!(FRAGMENT_SECTORS as usize * SECTOR_BYTES == FRAGMENT_BYTES);
