//! The place of each file and directory of a tree in the volume, and the
//! bytes of the volume that hold no file content.
//!
//! The order of the clusters:
//! - The names of each directory are in the order of their bytes.
//! - A file takes the next free clusters, with none for a file of no bytes.
//! - A directory takes the clusters of its own entries, and then its names
//!   take theirs before the next name of its parent does.

use std::collections::{BTreeMap, BTreeSet};

use cellgov_ps3_abi::format::fat::{
    long_name_entries, long_name_entry_count, NameChange, ShortEntry, ShortName, ATTRIBUTE_ARCHIVE,
    ATTRIBUTE_DIRECTORY, ATTRIBUTE_HIDDEN, ATTRIBUTE_SYSTEM, CHAIN_END, ENTRY_BYTES, FAT_COUNT,
    FIRST_CLUSTER, LONG_NAME_LIMIT, ROOT_ENTRIES,
};

use super::geometry::{Geometry, ROOT_BYTES};

use super::FlashVolumeError;
use crate::kernel::host_tree::{join, Node, NodeKind};

/// The date of each entry, 1980-01-01: the first that the format holds.
const ENTRY_DATE: u16 = 0x0021;

/// The attribute of each directory, and of its entries `.` and `..`.
///
/// Facts: `lv2.fs.flash_directory_mode`, `lv2.fat.entry_write.dot_attribute`.
const DIRECTORY: u8 = ATTRIBUTE_DIRECTORY | ATTRIBUTE_SYSTEM;

/// The attribute of each file of `/dev_flash`.
pub(super) const DEV_FLASH_FILE: u8 = ATTRIBUTE_ARCHIVE | ATTRIBUTE_SYSTEM;

/// The attribute of each file of `/dev_flash3`.
pub(super) const DEV_FLASH3_FILE: u8 = ATTRIBUTE_ARCHIVE | ATTRIBUTE_SYSTEM | ATTRIBUTE_HIDDEN;

/// A tree with a place for each of its files and directories.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Placed {
    /// The sectors before the first cluster: the boot sector, the FATs and
    /// the root directory.
    pub head: Vec<u8>,
    /// What each run of clusters holds, in rising order. The runs leave no
    /// cluster free between them.
    pub runs: Vec<Run>,
}

impl Placed {
    /// A volume of `geometry` with no name in its root directory.
    pub fn empty(geometry: Geometry) -> Self {
        Self {
            head: head(geometry, &[], Vec::new()),
            runs: Vec::new(),
        }
    }
}

/// The sectors of a volume of `geometry` before its first cluster. `links`
/// holds the FAT entry of each cluster in use, and `root` starts the root
/// directory, with zeros after it.
fn head(geometry: Geometry, links: &[u16], mut root: Vec<u8>) -> Vec<u8> {
    let mut fat = geometry.fat_type.table(links);
    fat.resize(geometry.fat_bytes(), 0);
    root.resize(ROOT_BYTES, 0);
    let mut head = geometry.boot_sector().to_bytes().to_vec();
    for _ in 0..FAT_COUNT {
        head.extend_from_slice(&fat);
    }
    head.extend_from_slice(&root);
    head
}

/// Consecutive clusters with one content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Run {
    /// The first cluster, counted from the first cluster of the volume.
    pub first: usize,
    /// The content.
    pub content: RunContent,
}

/// The content of the clusters of a [`Run`]. The rest of its last cluster
/// is 0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum RunContent {
    /// The entries of a directory, with the empty entry that ends the list.
    Directory(Vec<u8>),
    /// A file.
    File {
        /// The path of the file inside the tree.
        path: String,
        /// The bytes of the file, at least 1.
        size: u32,
    },
}

/// Gives each node of the root directory `root` its place in a volume of
/// `geometry`. `file_attribute` is the attribute of each file.
///
/// The order of `root` and of each directory below it has no effect.
///
/// # Errors
///
/// Returns a [`FlashVolumeError`] in these cases:
/// - the volume cannot hold a name, or two names of a directory together;
/// - the root directory has too many entries;
/// - a file is too large for its entry;
/// - the clusters of the volume do not hold the tree.
pub(super) fn place(
    root: &[Node],
    geometry: Geometry,
    file_attribute: u8,
) -> Result<Placed, FlashVolumeError> {
    let names = named(root, "")?;
    let entries = entry_count(&names);
    if entries > usize::from(ROOT_ENTRIES) {
        return Err(FlashVolumeError::RootFull {
            entries,
            limit: usize::from(ROOT_ENTRIES),
        });
    }
    let mut placer = Placer {
        geometry,
        file_attribute,
        links: Vec::new(),
        runs: Vec::new(),
    };
    let directory = placer.entries_of(&names, "", 0)?;
    Ok(Placed {
        head: head(geometry, &placer.links, directory),
        runs: placer.runs,
    })
}

/// A node with its short name.
struct Named<'a> {
    node: &'a Node,
    path: String,
    short: [u8; 11],
    /// Whether the entry has long name entries before it.
    long: bool,
}

/// The nodes of the directory `parent` with their short names, in the
/// order of the names.
///
/// The function assigns the numeric tails after all other short names. Each
/// tail takes the lowest number from 1 whose short name no entry of the
/// directory has.
fn named<'a>(nodes: &'a [Node], parent: &str) -> Result<Vec<Named<'a>>, FlashVolumeError> {
    let mut nodes: Vec<&Node> = nodes.iter().collect();
    nodes.sort_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes()));
    let mut names = Vec::with_capacity(nodes.len());
    let mut lossy = Vec::new();
    let mut taken = BTreeSet::new();
    for (index, node) in nodes.into_iter().enumerate() {
        let path = join(parent, &node.name);
        let characters = node.name.chars().count();
        if characters > LONG_NAME_LIMIT {
            return Err(FlashVolumeError::LongName {
                path,
                characters,
                limit: LONG_NAME_LIMIT,
            });
        }
        let Some(short) = ShortName::of(&node.name) else {
            return Err(FlashVolumeError::Name { path });
        };
        let change = short.change();
        let bytes = short.to_bytes();
        if change == NameChange::Lossy {
            lossy.push((index, short));
        } else if !taken.insert(bytes) {
            return Err(FlashVolumeError::SameShortName { path });
        }
        names.push(Named {
            node,
            path,
            short: bytes,
            long: change != NameChange::None,
        });
    }
    // For each converted short name, the next number to try. Entries of the
    // directory have each lower number.
    let mut next = BTreeMap::new();
    for (index, short) in lossy {
        let from = next.entry(short.to_bytes()).or_insert(1u32);
        let tailed = (*from..)
            .map_while(|number| Some((number, short.with_tail(number)?)))
            .find(|(_, name)| taken.insert(*name));
        let Some((number, tailed)) = tailed else {
            return Err(FlashVolumeError::NoNumericTail {
                path: names.swap_remove(index).path,
            });
        };
        *from = number + 1;
        names[index].short = tailed;
    }
    Ok(names)
}

/// The entries that `names` take in their directory, with the empty entry
/// that ends the list.
fn entry_count(names: &[Named<'_>]) -> usize {
    let entries = |name: &Named<'_>| match name.long {
        true => long_name_entry_count(&name.node.name) + 1,
        false => 1,
    };
    names.iter().map(entries).sum::<usize>() + 1
}

/// The clusters of a tree while its files and directories take their
/// places.
struct Placer {
    geometry: Geometry,
    file_attribute: u8,
    /// The FAT entry of each cluster in use, from the first cluster.
    links: Vec<u16>,
    runs: Vec<Run>,
}

impl Placer {
    /// Gives the next free clusters to `path`, which has `bytes` bytes, and
    /// returns the number of the first one. The number is 0 for no bytes.
    fn take(&mut self, path: &str, bytes: u64) -> Result<u16, FlashVolumeError> {
        let needed = bytes.div_ceil(self.geometry.cluster_bytes() as u64);
        let used = self.used() as u64;
        let left = u64::from(self.geometry.clusters) - used;
        if needed > left {
            return Err(FlashVolumeError::Full {
                path: path.to_owned(),
                needed,
                left,
            });
        }
        if needed == 0 {
            return Ok(0);
        }
        let first = used as u16 + FIRST_CLUSTER;
        let last = first + (needed - 1) as u16;
        self.links.extend(first + 1..=last);
        self.links.push(CHAIN_END);
        Ok(first)
    }

    /// The clusters in use.
    fn used(&self) -> usize {
        self.links.len()
    }

    /// The short and long entries of `names`, the names of the directory
    /// `path`. `own` is the first cluster of that directory, 0 for the root.
    /// Places the files and the directories of `names`.
    fn entries_of(
        &mut self,
        names: &[Named<'_>],
        path: &str,
        own: u16,
    ) -> Result<Vec<u8>, FlashVolumeError> {
        let mut entries = Vec::new();
        for name in names {
            let (attribute, first_cluster, size) = match &name.node.kind {
                NodeKind::File(size) => {
                    let (first, size) = self.file(&name.path, *size)?;
                    (self.file_attribute, first, size)
                }
                NodeKind::Directory(nodes) => {
                    let first = self.directory(&name.path, nodes, own)?;
                    (DIRECTORY, first, 0)
                }
            };
            if name.long {
                for part in long_name_entries(&name.node.name, &name.short) {
                    entries.extend_from_slice(&part);
                }
            }
            entries.extend_from_slice(&entry(name.short, attribute, first_cluster, size));
        }
        debug_assert_eq!(
            entries.len() + ENTRY_BYTES,
            entry_count(names) * ENTRY_BYTES,
            "the clusters of {path:?} were taken for another number of entries"
        );
        Ok(entries)
    }

    /// Places the file `path` of `size` bytes. Returns its first cluster and
    /// its size.
    fn file(&mut self, path: &str, size: u64) -> Result<(u16, u32), FlashVolumeError> {
        let Ok(bytes) = u32::try_from(size) else {
            return Err(FlashVolumeError::FileSize {
                path: path.to_owned(),
                size,
            });
        };
        let run = self.used();
        let first = self.take(path, size)?;
        if first != 0 {
            self.runs.push(Run {
                first: run,
                content: RunContent::File {
                    path: path.to_owned(),
                    size: bytes,
                },
            });
        }
        Ok((first, bytes))
    }

    /// Places the directory `path` with the names `nodes`, and then those
    /// names. `parent` is the first cluster of its parent, 0 for the root.
    /// Returns the first cluster of the directory.
    fn directory(
        &mut self,
        path: &str,
        nodes: &[Node],
        parent: u16,
    ) -> Result<u16, FlashVolumeError> {
        const DOTS: usize = 2;
        let names = named(nodes, path)?;
        let bytes = (DOTS + entry_count(&names)) * ENTRY_BYTES;
        let first = self.used();
        let own = self.take(path, bytes as u64)?;
        let run = self.runs.len();
        // This run holds the position of the directory in `runs`, before the
        // runs of its files, until its entries exist.
        self.runs.push(Run {
            first,
            content: RunContent::Directory(Vec::new()),
        });
        let mut content = Vec::with_capacity(bytes);
        content.extend_from_slice(&entry(*b".          ", DIRECTORY, own, 0));
        content.extend_from_slice(&entry(*b"..         ", DIRECTORY, parent, 0));
        content.extend(self.entries_of(&names, path, own)?);
        // The empty entry that ends the list can have a cluster of its own.
        content.resize(bytes, 0);
        self.runs[run].content = RunContent::Directory(content);
        Ok(own)
    }
}

fn entry(name: [u8; 11], attribute: u8, first_cluster: u16, size: u32) -> [u8; ENTRY_BYTES] {
    ShortEntry {
        name,
        attribute,
        date: ENTRY_DATE,
        first_cluster,
        size,
    }
    .to_bytes()
}
