//! A reader and a checker of a UFS2 volume by the rules of the LV2 kernel's
//! UFS driver and of the shell's file system check.
//!
//! The reader shares no code and no constant with a generator of a volume,
//! so it checks the generator independently.
//!
//! An address in a comment tells which code of firmware 4.93 has the check.
//! The other checks compare parts of the volume with each other, by the
//! layout of FreeBSD's `sys/ufs/ffs/fs.h`.

use std::collections::{BTreeMap, BTreeSet};

/// A read of whole sectors: the first sector, and the buffer to fill.
type ReadSectors<'a> = Box<dyn Fn(u64, &mut [u8]) + 'a>;

/// A mounted UFS2 volume.
pub struct UfsReader<'a> {
    read: ReadSectors<'a>,
    superblock: Vec<u8>,
}

/// One file or directory of a volume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UfsEntry {
    /// The path from the root, with `/` between its names. It is empty for
    /// the root.
    pub path: String,
    /// The number of the inode.
    pub number: u32,
    /// The 256 bytes of the inode.
    pub inode: Vec<u8>,
    /// The bytes of a file, or `None` for a directory.
    pub content: Option<Vec<u8>>,
}

/// What the files and directories of a volume use.
#[derive(Default)]
struct Used {
    /// The fragments that an inode reaches.
    fragments: BTreeSet<u64>,
    /// The number of directory entries that name each inode.
    links: BTreeMap<u32, u16>,
    directories: BTreeSet<u32>,
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([bytes[at], bytes[at + 1]])
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(bytes[at..at + 4].try_into().expect("4 bytes"))
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    u64::from_be_bytes(bytes[at..at + 8].try_into().expect("8 bytes"))
}

/// Whether the bit `index` of `map` is set. The low bit of a byte is the
/// first one.
fn bit(map: &[u8], index: usize) -> bool {
    map[index / 8] >> (index % 8) & 1 != 0
}

/// Whether the superblock `bytes` from the byte `place` is one that the
/// kernel's mount takes.
fn kernel_takes(bytes: &[u8], place: u64) -> bool {
    // [OFW-4.93 lv2_kernel a:0x80000000002CA898-0x80000000002CA8CC]
    let magic = u32_at(bytes, 1372) == 0x1954_0119;
    // [OFW-4.93 lv2_kernel a:0x80000000002CAAA0-0x80000000002CAABC]
    let location = u64_at(bytes, 1000) == place || bytes[211] & 0x80 == 0;
    // [OFW-4.93 lv2_kernel a:0x80000000002CA8D0-0x80000000002CA8E4]
    let block_size = (0x560..=0x1_0000).contains(&u32_at(bytes, 48));
    magic && location && block_size
}

/// Whether the superblock `bytes` from the byte `place` is one that the
/// shell's check takes.
fn shell_takes(bytes: &[u8], place: u64) -> bool {
    // [OFW-4.93 sys/internal/libfs_utility.sprx a:0x2AA40-0x2AA4C]
    let location = u32_at(bytes, 1372) == 0x1954_0119 && u64_at(bytes, 1000) == place;
    // [OFW-4.93 sys/internal/libfs_utility.sprx a:0x2A924-0x2A938]
    location && u32_at(bytes, 44) > 0 && u32_at(bytes, 48) > 4095
}

/// The offsets of the fields that the shell's check compares with the last
/// copy of the superblock
/// [OFW-4.93 sys/internal/libfs_utility.sprx a:0x2AA00-0x2AA0C]
/// [OFW-4.93 sys/internal/libfs_utility.sprx a:0x2AB50-0x2AC8C].
const COMPARED: [usize; 21] = [
    8, 12, 16, 20, 44, 48, 52, 56, 72, 76, 80, 84, 96, 100, 104, 116, 120, 156, 184, 188, 1372,
];

impl<'a> UfsReader<'a> {
    /// Mounts the volume at the start of a device of `device_sectors`
    /// sectors, after the checks of the shell and of the kernel's mount for
    /// writes.
    ///
    /// `read(first, buffer)` fills `buffer` with the sectors of 512 bytes
    /// from `first`.
    ///
    /// # Panics
    ///
    /// Panics if one of these conditions is true:
    ///
    /// - The kernel's mount refuses the volume, or writes a message about it.
    /// - The shell's check does not give its result for a clean volume.
    /// - A field of the superblock does not agree with the other fields, or
    ///   the volume does not fit in the device.
    pub fn mount(device_sectors: u64, read: impl Fn(u64, &mut [u8]) + 'a) -> Self {
        let mut superblock = vec![0u8; 8192];
        // [OFW-4.93 lv2_kernel a:0x80000000002CA83C-0x80000000002CA894]
        read(65536 / 512, &mut superblock);
        assert!(kernel_takes(&superblock, 65536), "the kernel's superblock");
        assert!(shell_takes(&superblock, 65536), "the shell's superblock");
        let reader = Self {
            read: Box::new(read),
            superblock,
        };
        reader.check_geometry(device_sectors);
        reader.check_kernel_mount();
        reader.check_shell_result();
        reader
    }

    /// The word of the superblock at the byte `at`.
    fn word(&self, at: usize) -> u64 {
        u64::from(u32_at(&self.superblock, at))
    }

    /// The doubleword of the superblock at the byte `at`.
    fn long(&self, at: usize) -> u64 {
        u64_at(&self.superblock, at)
    }

    fn block_bytes(&self) -> u64 {
        self.word(48)
    }

    fn fragment_bytes(&self) -> u64 {
        self.word(52)
    }

    fn block_fragments(&self) -> u64 {
        self.word(56)
    }

    fn groups(&self) -> u64 {
        self.word(44)
    }

    fn group_inodes(&self) -> u64 {
        self.word(184)
    }

    fn group_fragments(&self) -> u64 {
        self.word(188)
    }

    /// The `bytes` bytes from the fragment `fragment`.
    fn fragments(&self, fragment: u64, bytes: u64) -> Vec<u8> {
        let mut read = vec![0xA5; bytes.next_multiple_of(512) as usize];
        // fs_fsbtodb.
        (self.read)(fragment << self.word(100), &mut read);
        read.truncate(bytes as usize);
        read
    }

    /// Checks the fields of the superblock against each other and against the
    /// size of the device.
    fn check_geometry(&self, device_sectors: u64) {
        let (block, fragment) = (self.block_bytes(), self.fragment_bytes());
        assert!(block.is_power_of_two() && fragment.is_power_of_two());
        assert_eq!(block, fragment * self.block_fragments(), "fs_frag");
        assert_eq!(self.word(72), u64::from(!(block as u32 - 1)), "fs_bmask");
        assert_eq!(self.word(76), u64::from(!(fragment as u32 - 1)), "fs_fmask");
        assert_eq!(1 << self.word(80), block, "fs_bshift");
        assert_eq!(1 << self.word(84), fragment, "fs_fshift");
        assert_eq!(1 << self.word(96), self.block_fragments(), "fs_fragshift");
        assert_eq!(512 << self.word(100), fragment, "fs_fsbtodb");
        assert_eq!(self.word(116), block / 8, "fs_nindir");
        assert_eq!(self.word(120), block / 256, "fs_inopb");
        assert_eq!(self.word(860), block, "fs_maxbsize");
        assert_eq!(self.long(1336), block - 1, "fs_qbmask");
        assert_eq!(self.long(1344), fragment - 1, "fs_qfmask");
        let (size, per_group) = (self.long(1080), self.group_fragments());
        assert!(size * (fragment / 512) <= device_sectors, "fs_size");
        assert_eq!(self.groups(), size.div_ceil(per_group), "fs_ncg");
        assert_eq!(per_group % self.block_fragments(), 0, "fs_fpg");
        assert_eq!(self.group_inodes() % self.word(120), 0, "fs_ipg");
        // The parts of a group follow each other: the copy of the superblock,
        // the map, the inodes and the data.
        let parts = [8, 12, 16, 20].map(|at| self.word(at));
        let after_first = (65536 + 8192u64).div_ceil(block) * self.block_fragments();
        assert_eq!(parts[0], after_first, "fs_sblkno");
        assert!(parts[1] >= parts[0] + 8192 / fragment, "fs_cblkno");
        assert!(parts[2] >= parts[1] + self.word(160).div_ceil(fragment));
        let inode_fragments = self.group_inodes() * 256 / fragment;
        assert_eq!(parts[3], parts[2] + inode_fragments, "fs_dblkno");
        let last = size - (self.groups() - 1) * per_group;
        assert!(last >= parts[3], "the last group does not hold its inodes");
        let summary_fragments = self.word(156).div_ceil(fragment);
        assert!(self.word(156) >= self.groups() * 16, "fs_cssize");
        assert_eq!(self.long(1096), parts[3], "fs_csaddr");
        let data = size - parts[0] - self.groups() * (parts[3] - parts[0]) - summary_fragments;
        assert_eq!(self.long(1088), data, "fs_dsize");
    }

    /// The checks of the kernel's mount after it takes the superblock.
    fn check_kernel_mount(&self) {
        // The kernel reads the word at 52 of the byte 0x14000 before it reads
        // the superblock. A 2048 there selects sectors of 512 bytes for a
        // drive with sectors of 4096.
        // [OFW-4.93 lv2_kernel a:0x80000000002BC070-0x80000000002BC0B4]
        // [OFW-4.93 lv2_kernel a:0x80000000002BC0C0-0x80000000002BC0E4]
        let mut probe = vec![0u8; 4096];
        (self.read)(0x14000 / 512, &mut probe);
        assert_eq!(u64::from(u32_at(&probe, 52)), self.fragment_bytes());
        // [OFW-4.93 lv2_kernel a:0x80000000002CA90C-0x80000000002CA974]
        let flags = self.word(1312);
        let clean = self.superblock[209] != 0;
        assert!(clean || flags & 0x6 == 0x2, "the volume is not clean");
        // One area of the kernel holds the summaries and 5 bytes for each group.
        // [OFW-4.93 lv2_kernel a:0x80000000002CAC4C-0x80000000002CAC7C]
        assert!(self.word(156) + 5 * self.groups() <= 0x2_0000, "fs_cssize");
        // The kernel writes a message for each of these. It clears the counts
        // of pending blocks and inodes.
        // [OFW-4.93 lv2_kernel a:0x80000000002CAAF8-0x80000000002CAB48]
        // [OFW-4.93 lv2_kernel a:0x80000000002CAFE8-0x80000000002CB01C]
        assert_eq!((self.long(1104), self.word(1112)), (0, 0), "pending");
        assert_eq!(flags & 0x30, 0, "fs_flags");
        // A snapshot makes the kernel read its inode.
        // [OFW-4.93 lv2_kernel a:0x80000000002CB17C-0x80000000002CB18C]
        assert_eq!(self.word(1116), 0, "fs_snapinum");
    }

    /// The checks of the shell's `fsck_cfs -F`, with the result 7 of a clean
    /// volume. The shell also mounts a volume that gives 0, which is not
    /// clean.
    fn check_shell_result(&self) {
        // [OFW-4.93 sys/internal/libfs_utility.sprx a:0x2A998-0x2A9F4]
        let last = (self.groups() - 1) * self.group_fragments() + self.word(8);
        let copy = self.fragments(last, self.word(104));
        for at in COMPARED {
            assert_eq!(
                u32_at(&copy, at),
                u32_at(&self.superblock, at),
                "the word {at} of the last copy of the superblock"
            );
        }
        let flags = self.word(1312);
        // [OFW-4.93 sys/internal/libfs_utility.sprx a:0x251E4-0x251F4]
        assert_eq!(flags & 4, 0, "the volume asks for a full check");
        // [OFW-4.93 sys/internal/libfs_utility.sprx a:0x251F8-0x25200]
        assert_eq!(flags & 2, 2, "the volume selects no soft updates");
        // [OFW-4.93 sys/internal/libfs_utility.sprx a:0x253D8-0x253E4]
        assert_eq!(self.superblock[209], 1, "the volume is not clean");
    }

    /// The files and directories of the volume. The root comes first, and
    /// each directory comes before the names that it holds.
    ///
    /// # Panics
    ///
    /// Panics if one of these conditions is true:
    ///
    /// - An inode, a directory or a pointer is not well formed.
    /// - Two inodes use one fragment.
    /// - A count of blocks or of links is wrong.
    /// - A byte after the end of a file is not 0.
    /// - The map or the summary of a cylinder group does not agree with what
    ///   the files and directories use.
    pub fn entries(&self) -> Vec<UfsEntry> {
        let mut used = Used::default();
        let mut found = Vec::new();
        self.visit(2, 2, String::new(), 4, &mut used, &mut found);
        for entry in &found {
            let links = u16_at(&entry.inode, 2);
            assert_eq!(
                links, used.links[&entry.number],
                "links of {:?}",
                entry.path
            );
        }
        self.check_groups(&used);
        found
    }

    /// The bytes of the inode `number`.
    fn inode(&self, number: u32) -> Vec<u8> {
        let number = u64::from(number);
        assert!(number < self.groups() * self.group_inodes(), "{number}");
        let group = number / self.group_inodes();
        let index = number % self.group_inodes();
        let block = group * self.group_fragments()
            + self.word(16)
            + index / self.word(120) * self.block_fragments();
        let at = (index % self.word(120) * 256) as usize;
        self.fragments(block, self.block_bytes())[at..at + 256].to_vec()
    }

    /// Adds the inode `number`, which a directory entry of the type `kind`
    /// names as `path`, and all that is below it.
    fn visit(
        &self,
        number: u32,
        parent: u32,
        path: String,
        kind: u8,
        used: &mut Used,
        found: &mut Vec<UfsEntry>,
    ) {
        let inode = self.inode(number);
        let mode = u16_at(&inode, 0);
        // The type of an entry is the type bits of the mode.
        assert_eq!(mode >> 12, u16::from(kind), "the type of {path:?}");
        assert_ne!(u32_at(&inode, 80), 0, "the generation of {path:?}");
        let content = self.content(&inode, &path, used);
        let directory = kind == 4;
        let at = found.len();
        found.push(UfsEntry {
            path: path.clone(),
            number,
            inode,
            content: None,
        });
        if !directory {
            assert_eq!(kind, 8, "{path:?} is neither a file nor a directory");
            *used.links.entry(number).or_default() += 1;
            found[at].content = Some(content);
            return;
        }
        assert!(used.directories.insert(number), "a second name of {path:?}");
        let names = directory_entries(&content, &path);
        assert_eq!(names[0], (number, 4, ".".into()), "the start of {path:?}");
        assert_eq!(names[1], (parent, 4, "..".into()), "the start of {path:?}");
        *used.links.entry(number).or_default() += 1;
        *used.links.entry(parent).or_default() += 1;
        let mut seen = BTreeSet::new();
        for (inode, kind, name) in names.into_iter().skip(2) {
            assert!(seen.insert(name.clone()), "a second {name} in {path:?}");
            let inside = match path.as_str() {
                "" => name,
                path => format!("{path}/{name}"),
            };
            if kind == 4 {
                // The entry of the parent names the directory too.
                *used.links.entry(inode).or_default() += 1;
            }
            self.visit(inode, number, inside, kind, used, found);
        }
    }

    /// The bytes that the inode `inode` of `path` holds.
    fn content(&self, inode: &[u8], path: &str, used: &mut Used) -> Vec<u8> {
        let size = u64_at(inode, 16);
        assert!(size <= self.long(1328), "the size of {path:?}");
        let block_bytes = self.block_bytes();
        let mut left = size.div_ceil(block_bytes);
        let mut blocks = Vec::new();
        let mut indirect = 0;
        for index in 0..12 {
            let pointer = u64_at(inode, 112 + 8 * index);
            assert_eq!(pointer != 0, left > 0, "the pointer {index} of {path:?}");
            if left > 0 {
                blocks.push(pointer);
                left -= 1;
            }
        }
        for level in 1..=3 {
            let pointer = u64_at(inode, 200 + 8 * level);
            assert_eq!(pointer != 0, left > 0, "level {level} of {path:?}");
            if left > 0 {
                self.pointers(pointer, level, &mut left, &mut blocks, &mut indirect, used);
            }
        }
        // Only an inode with no indirect block has a last block in part.
        let last_fragments = match (blocks.len() as u64, indirect) {
            (0, _) => 0,
            (count, 0) => (size - (count - 1) * block_bytes).div_ceil(self.fragment_bytes()),
            _ => self.block_fragments(),
        };
        let mut content = Vec::new();
        let mut fragments = indirect * self.block_fragments();
        for (index, &block) in blocks.iter().enumerate() {
            let count = if index + 1 == blocks.len() {
                last_fragments
            } else {
                self.block_fragments()
            };
            fragments += count;
            self.take(block, count, path, used);
            content.extend(self.fragments(block, count * self.fragment_bytes()));
        }
        let sectors = fragments * self.fragment_bytes() / 512;
        assert_eq!(u64_at(inode, 24), sectors, "di_blocks of {path:?}");
        let end = content.split_off(size as usize);
        assert!(end.iter().all(|&byte| byte == 0), "the end of {path:?}");
        content
    }

    /// Adds the blocks that the indirect block at `block` reaches through
    /// `level` levels, until `left` is 0.
    fn pointers(
        &self,
        block: u64,
        level: usize,
        left: &mut u64,
        blocks: &mut Vec<u64>,
        indirect: &mut u64,
        used: &mut Used,
    ) {
        *indirect += 1;
        self.take(block, self.block_fragments(), "an indirect block", used);
        for pointer in self.fragments(block, self.block_bytes()).chunks(8) {
            let pointer = u64_at(pointer, 0);
            assert_eq!(pointer != 0, *left > 0, "a pointer of the block {block}");
            if *left == 0 {
                continue;
            }
            if level > 1 {
                self.pointers(pointer, level - 1, left, blocks, indirect, used);
            } else {
                blocks.push(pointer);
                *left -= 1;
            }
        }
    }

    /// Marks `count` fragments from the start of the block at `first` as
    /// used.
    fn take(&self, first: u64, count: u64, path: &str, used: &mut Used) {
        assert_eq!(first % self.block_fragments(), 0, "a block of {path:?}");
        for fragment in first..first + count {
            assert!(self.is_data(fragment), "{fragment} of {path:?}");
            assert!(used.fragments.insert(fragment), "{fragment} of {path:?}");
        }
    }

    /// Whether a file or a directory can take the fragment `fragment`.
    fn is_data(&self, fragment: u64) -> bool {
        let group = fragment / self.group_fragments();
        let inside = fragment % self.group_fragments();
        let from = match group {
            0 => self.word(20) + self.word(156).div_ceil(self.fragment_bytes()),
            _ => self.word(20),
        };
        fragment < self.long(1080) && (inside >= from || group > 0 && inside < self.word(8))
    }

    /// Checks the map and the summary of each cylinder group.
    fn check_groups(&self, used: &Used) {
        // [OFW-4.93 lv2_kernel a:0x80000000002CAD3C-0x80000000002CAD80]
        let summaries = self.fragments(self.long(1096), self.word(156));
        let mut total = [0u64; 4];
        for group in 0..self.groups() {
            let summary = self.check_group(group, used);
            let at = group as usize * 16;
            for (index, count) in summary.into_iter().enumerate() {
                let held = u32_at(&summaries, at + 4 * index);
                assert_eq!(u64::from(held), count, "the summary of the group {group}");
                total[index] += count;
            }
        }
        // fs_cstotal.
        assert_eq!([1008, 1016, 1024, 1032].map(|at| self.long(at)), total);
    }

    /// Checks the group `group`, and gives its counts of directories, free
    /// blocks, free inodes and free fragments.
    fn check_group(&self, group: u64, used: &Used) -> [u64; 4] {
        let base = group * self.group_fragments();
        let size = (self.long(1080) - base).min(self.group_fragments());
        let map = self.fragments(base + self.word(12), self.word(160));
        let word = |at: usize| u64::from(u32_at(&map, at));
        // [OFW-4.93 lv2_kernel a:0x80000000001F1AC0-0x80000000001F1AD8]
        assert_eq!(word(4), 0x0009_0255, "cg_magic of the group {group}");
        assert_eq!(word(12), group, "cg_cgx");
        assert_eq!(word(20), size, "cg_ndblk");
        assert_eq!(word(116), self.group_inodes(), "cg_niblk");
        assert_eq!(word(112), size / self.block_fragments(), "cg_nclusterblks");
        // The maps follow the fields and do not cross each other.
        let bytes_of = |count: u64| count.div_ceil(8) as usize;
        let [inodes_at, free_at, end, runs_at, blocks_at] =
            [92, 96, 100, 104, 108].map(|at| word(at) as usize);
        let group_blocks = self.group_fragments() / self.block_fragments();
        let clusters = self.word(1316) as usize;
        assert!(inodes_at >= 168);
        assert!(free_at >= inodes_at + bytes_of(self.group_inodes()));
        // The first count is for runs of 0 blocks, and no one uses it.
        assert!(runs_at + 4 >= free_at + bytes_of(self.group_fragments()));
        assert!(blocks_at >= runs_at + 4 * (clusters + 1));
        assert!(end >= blocks_at + bytes_of(group_blocks));
        assert!(end <= map.len(), "the maps of the group {group}");

        let directories = self.check_inodes(group, &map[inodes_at..], word(120), used);
        let free_inodes = (0..self.group_inodes() as usize)
            .filter(|&inode| !bit(&map[inodes_at..], inode))
            .count() as u64;
        let (mut free_blocks, mut free_fragments) = (0, 0);
        let mut fragment_runs = vec![0u64; self.block_fragments() as usize];
        let mut block_runs = vec![0u64; clusters + 1];
        let mut block_run = 0;
        // The map has bits for a whole group, also in a last group that is
        // shorter. The shell's check sets none after the end of the group.
        // [OFW-4.93 sys/internal/libfs_utility.sprx a:0x29A9C-0x29AA4]
        for block in 0..group_blocks {
            let first = block * self.block_fragments();
            let mut run = 0;
            let mut free = 0;
            for inside in first..first + self.block_fragments() {
                let is_free = bit(&map[free_at..], inside as usize);
                let expected = inside < size
                    && self.is_data(base + inside)
                    && !used.fragments.contains(&(base + inside));
                assert_eq!(is_free, expected, "the fragment {}", base + inside);
                if is_free {
                    free += 1;
                    run += 1;
                } else if run > 0 {
                    fragment_runs[run] += 1;
                    run = 0;
                }
            }
            let whole = free == self.block_fragments();
            assert_eq!(bit(&map[blocks_at..], block as usize), whole);
            if whole {
                free_blocks += 1;
                block_run += 1;
                continue;
            }
            free_fragments += free;
            if run > 0 {
                fragment_runs[run] += 1;
            }
            if block_run > 0 {
                block_runs[block_run.min(clusters)] += 1;
                block_run = 0;
            }
        }
        if block_run > 0 {
            block_runs[block_run.min(clusters)] += 1;
        }
        for (length, runs) in fragment_runs.into_iter().enumerate() {
            assert_eq!(word(52 + 4 * length), runs, "cg_frsum of {length}");
        }
        for (length, runs) in block_runs.into_iter().enumerate().skip(1) {
            assert_eq!(word(runs_at + 4 * length), runs, "the runs of {length}");
        }
        let summary = [directories, free_blocks, free_inodes, free_fragments];
        assert_eq!([24, 28, 32, 36].map(word), summary, "cg_cs of {group}");
        summary
    }

    /// Checks the used inodes of the group `group` against its map `map`, and
    /// gives the number of its directories. A checker reads the first
    /// `initialized` inodes of the group.
    fn check_inodes(&self, group: u64, map: &[u8], initialized: u64, used: &Used) -> u64 {
        assert!(initialized <= self.group_inodes(), "cg_initediblk");
        // The kernel clears the whole block of inodes that holds the first one
        // after these.
        // [OFW-4.93 lv2_kernel a:0x80000000001F44CC-0x80000000001F44F8]
        assert_eq!(initialized % self.word(120), 0, "cg_initediblk");
        let first = group * self.group_inodes();
        for index in 0..self.group_inodes() {
            let number = (first + index) as u32;
            // The inodes 0 and 1 hold nothing and are in use.
            let expected = number < 2 || used.links.contains_key(&number);
            assert_eq!(bit(map, index as usize), expected, "the inode {number}");
            assert!(!expected || index < initialized, "the inode {number}");
        }
        for start in (0..initialized).step_by(self.word(120) as usize) {
            let block = group * self.group_fragments()
                + self.word(16)
                + start / self.word(120) * self.block_fragments();
            let inodes = self.fragments(block, self.block_bytes());
            for (index, inode) in inodes.chunks(256).enumerate() {
                let number = (first + start) as u32 + index as u32;
                let empty = inode.iter().all(|&byte| byte == 0);
                let used = used.links.contains_key(&number);
                assert_eq!(!empty, used, "the inode {number}");
            }
        }
        let range = first as u32..(first + self.group_inodes()) as u32;
        used.directories.range(range).count() as u64
    }
}

/// The inode, the type and the name of each entry of the directory `path`,
/// whose bytes are `content`.
fn directory_entries(content: &[u8], path: &str) -> Vec<(u32, u8, String)> {
    assert!(!content.is_empty() && content.len().is_multiple_of(512));
    let mut entries = Vec::new();
    for part in content.chunks(512) {
        let mut at = 0;
        while at < 512 {
            let length = usize::from(u16_at(part, at + 4));
            let name_bytes = usize::from(part[at + 7]);
            let need = (8 + name_bytes + 1).next_multiple_of(4);
            assert!(length >= need && length.is_multiple_of(4), "{path:?}, {at}");
            assert!(at + length <= 512, "{path:?}: an entry leaves its part");
            let inode = u32_at(part, at);
            assert_ne!(inode, 0, "an empty entry in {path:?}");
            let name = &part[at + 8..at + 8 + name_bytes];
            assert!(name_bytes > 0 && !name.contains(&0) && !name.contains(&b'/'));
            let rest = &part[at + 8 + name_bytes..at + length];
            assert!(rest.iter().all(|&byte| byte == 0), "after a name");
            let name = String::from_utf8(name.to_vec()).expect("a name in UTF-8");
            entries.push((inode, part[at + 6], name));
            at += length;
        }
    }
    entries
}
