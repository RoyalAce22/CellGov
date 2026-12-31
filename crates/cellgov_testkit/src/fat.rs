//! A reader of a FAT12 or FAT16 volume by the rules of the LV2 kernel's FAT
//! driver.
//!
//! The reader shares no code and no constant with a generator of a volume.
//! Thus a wrong value in the generator cannot also be wrong in the reader.

use std::collections::BTreeSet;

/// A read of whole sectors: the first sector, and the buffer to fill.
type ReadSectors<'a> = Box<dyn Fn(u64, &mut [u8]) + 'a>;

/// A mounted FAT12 or FAT16 volume.
pub struct FatReader<'a> {
    read: ReadSectors<'a>,
    /// The bits of one entry of the FAT.
    entry_bits: u32,
    /// The entries of the first FAT.
    fat: Vec<u16>,
    cluster_bytes: usize,
    clusters: u64,
    root_start: u64,
    root_sectors: u64,
    data_start: u64,
}

/// One file or directory of a volume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FatEntry {
    /// The path from the root, with `/` between its names.
    pub path: String,
    /// The 32 bytes of the short entry.
    pub entry: [u8; 32],
    /// The bytes of a file, or `None` for a directory.
    pub content: Option<Vec<u8>>,
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"))
}

/// The entries of a FAT with 12 bits for each: the entry of the cluster c is
/// in the 2 bytes at 3c/2, in the low bits for an even c and in the high bits
/// for an odd one.
fn entries_of_12_bits(fat: &[u8]) -> Vec<u16> {
    // [OFW-4.93 lv2_kernel a:0x8000000000175480-0x8000000000175494]
    (0..fat.len() * 2 / 3)
        .map(|cluster| {
            // [OFW-4.93 lv2_kernel a:0x800000000016BADC-0x800000000016BB04]
            let word = u16_at(fat, cluster + cluster / 2);
            // [OFW-4.93 lv2_kernel a:0x800000000016BFC8-0x800000000016BFF8]
            match cluster % 2 {
                0 => word & 0xFFF,
                _ => word >> 4,
            }
        })
        .collect()
}

impl<'a> FatReader<'a> {
    /// Mounts the volume at the start of a device of `device_sectors`
    /// sectors.
    ///
    /// `read(first, buffer)` fills `buffer` with the sectors from `first`.
    ///
    /// # Panics
    ///
    /// Panics if one of these conditions is true:
    ///
    /// - A check of the kernel's volume probe or of its FAT driver refuses the
    ///   boot sector.
    /// - A sector is not 512 bytes.
    /// - The volume has more clusters than a FAT16 volume.
    /// - The FAT is too small to have an entry for each cluster.
    /// - Two copies of the FAT differ.
    pub fn mount(device_sectors: u64, read: impl Fn(u64, &mut [u8]) + 'a) -> Self {
        let mut boot = [0u8; 512];
        read(0, &mut boot);
        // [OFW-4.93 lv2_kernel a:0x80000000001DA464-0x80000000001DA49C]
        assert_eq!(boot[510..], [0x55, 0xAA], "the signature");
        // [OFW-4.93 lv2_kernel a:0x80000000001DAC60-0x80000000001DAD80]
        let sector_bytes = u16_at(&boot, 11);
        assert_eq!(sector_bytes, 512, "the reader reads sectors of 512 bytes");
        let per_cluster = boot[13];
        assert!(
            per_cluster.is_power_of_two(),
            "{per_cluster} sectors per cluster"
        );
        let reserved = u64::from(u16_at(&boot, 14));
        assert_ne!(reserved, 0, "the reserved sectors");
        let fats = u64::from(boot[16]);
        // [OFW-4.93 lv2_kernel a:0x8000000000175250-0x8000000000175260]
        assert!(fats >= 2, "{fats} FATs");
        // [OFW-4.93 lv2_kernel a:0x80000000001DA610-0x80000000001DA718]
        let root_bytes = u64::from(u16_at(&boot, 17)) * 32;
        assert_ne!(root_bytes, 0, "the root entries");
        assert_eq!(root_bytes % 512, 0, "the root entries fill whole sectors");
        let fat_sectors = u64::from(u16_at(&boot, 22));
        assert_ne!(fat_sectors, 0, "the sectors per FAT");
        let total = match u16_at(&boot, 19) {
            0 => u64::from(u32_at(&boot, 32)),
            total => u64::from(total),
        };
        assert_ne!(total, 0, "the total sectors");
        // [OFW-4.93 lv2_kernel a:0x80000000001752C4-0x80000000001752F4]
        assert!(total <= device_sectors, "{total} of {device_sectors}");
        // [OFW-4.93 lv2_kernel a:0x800000000017539C-0x80000000001753F8]
        let root_start = reserved + fats * fat_sectors;
        let root_sectors = root_bytes / 512;
        let data_start = root_start + root_sectors;
        let clusters = (total - data_start) / u64::from(per_cluster);
        let entry_bits = match clusters {
            // [OFW-4.93 lv2_kernel a:0x8000000000175400-0x800000000017540C]
            0..=0xFF4 => 12,
            // [OFW-4.93 lv2_kernel a:0x80000000001756C0-0x80000000001756D0]
            0xFF5..=0xFFF4 => 16,
            _ => panic!("{clusters} clusters are not a FAT12 or FAT16 volume"),
        };
        let mut fat = vec![0u8; fat_sectors as usize * 512];
        read(reserved, &mut fat);
        let entries = match entry_bits {
            12 => entries_of_12_bits(&fat),
            _ => fat.chunks(2).map(|entry| u16_at(entry, 0)).collect(),
        };
        // The driver accepts a FAT that is too small, and lowers its cluster
        // count.
        // [OFW-4.93 lv2_kernel a:0x8000000000175498-0x80000000001754AC]
        assert!(
            entries.len() as u64 >= clusters + 2,
            "a FAT of {fat_sectors} sectors has no entry for each of {clusters} clusters"
        );
        for copy in 1..fats {
            let mut other = vec![0u8; fat.len()];
            read(reserved + copy * fat_sectors, &mut other);
            assert!(fat == other, "FAT {copy} differs from FAT 0");
        }
        Self {
            read: Box::new(read),
            entry_bits,
            fat: entries,
            cluster_bytes: usize::from(per_cluster) * 512,
            clusters,
            root_start,
            root_sectors,
            data_start,
        }
    }

    /// The bits of one entry of the FAT: 12 or 16.
    pub fn entry_bits(&self) -> u32 {
        self.entry_bits
    }

    /// The files and directories of the volume, in the order of the disk.
    ///
    /// Each directory comes before the names that it holds.
    ///
    /// # Panics
    ///
    /// Panics if one of these conditions is true:
    ///
    /// - The kernel's path lookup cannot find a name of the volume.
    /// - A chain of clusters leaves the volume or does not end.
    /// - A directory has a deleted entry, wrong dot entries, or no empty entry
    ///   at its end.
    /// - The high half of a first cluster is not 0.
    /// - A long name is not well formed.
    /// - The chain of a file does not agree with its size, or a byte after the
    ///   end of the file is not 0.
    pub fn entries(&self) -> Vec<FatEntry> {
        let mut root = vec![0u8; self.root_sectors as usize * 512];
        (self.read)(self.root_start, &mut root);
        let mut found = Vec::new();
        self.list(&root, "", [0, 0], &mut found);
        found
    }

    /// The numbers of the clusters in the chain from `first`.
    fn chain(&self, first: u16) -> Vec<u16> {
        let mut chain = vec![first];
        loop {
            let last = chain[chain.len() - 1];
            assert!(
                (2..self.clusters + 2).contains(&u64::from(last)),
                "cluster {last} is not in the volume"
            );
            assert!(chain.len() as u64 <= self.clusters, "a chain has no end");
            // [OFW-4.93 lv2_kernel a:0x800000000016BC58-0x800000000016BC7C]
            let next = self.fat[usize::from(last)];
            // The driver sets each bit above the entry before it compares.
            // [OFW-4.93 lv2_kernel a:0x800000000016C088-0x800000000016C098]
            if u32::from(next) | u32::MAX << self.entry_bits > 0xFFFF_FFF7 {
                return chain;
            }
            chain.push(next);
        }
    }

    /// The bytes of the clusters from `first`, up to the end of the last one.
    fn clusters_from(&self, first: u16) -> Vec<u8> {
        let mut bytes = Vec::new();
        for cluster in self.chain(first) {
            let at = bytes.len();
            bytes.resize(at + self.cluster_bytes, 0);
            let sector = u64::from(cluster - 2) * (self.cluster_bytes / 512) as u64;
            (self.read)(self.data_start + sector, &mut bytes[at..]);
        }
        bytes
    }

    /// Adds each file and directory under the directory `parent` to `found`.
    ///
    /// `directory` holds the entries of `parent`. `dots` holds the first
    /// cluster of `parent`, then that of the directory above it. The value for
    /// the root is 0.
    fn list(&self, directory: &[u8], parent: &str, dots: [u16; 2], found: &mut Vec<FatEntry>) {
        let mut long = LongName::default();
        let mut dots_seen = 0;
        let mut shorts = BTreeSet::new();
        for entry in directory.chunks(32) {
            // [OFW-4.93 lv2_kernel a:0x8000000000169B68-0x8000000000169B7C]
            if entry[0] == 0 {
                assert!(long.words.is_empty(), "a long name with no short entry");
                // [OFW-4.93 lv2_kernel a:0x800000000017CBF4-0x800000000017CC34]
                assert!(
                    parent.is_empty() || dots_seen == 2,
                    "{parent} has {dots_seen} of its 2 dot entries"
                );
                return;
            }
            assert_ne!(entry[0], 0xE5, "a deleted entry in {parent:?}");
            // [OFW-4.93 lv2_kernel a:0x8000000000169BD0-0x8000000000169BD8]
            if entry[11] == 0x0F {
                long.push(entry);
                continue;
            }
            let short: [u8; 11] = entry[..11].try_into().expect("11 bytes");
            let name = std::mem::take(&mut long).finish(&short);
            // The lookup skips an entry with bit 0x08.
            // [OFW-4.93 lv2_kernel a:0x8000000000169BDC-0x8000000000169BE4]
            assert_eq!(entry[11] & 0x08, 0, "the attribute of {name} in {parent:?}");
            // The reader takes an entry with bit 0x04 as the system does. For
            // another caller, the path walk sets a negative value, and the
            // bit 0x02 selects the value.
            // [OFW-4.93 lv2_kernel a:0x800000000016DA20-0x800000000016DA50]
            // [OFW-4.93 lv2_kernel a:0x800000000016E180-0x800000000016E19C]
            assert!(is_short_name(&short), "the short name {short:?} of {name}");
            // The lookup takes the first entry with the short name of a path.
            // [OFW-4.93 lv2_kernel a:0x8000000000169C30-0x8000000000169C70]
            assert!(
                shorts.insert(short),
                "{name} in {parent:?} has the short name of another entry"
            );
            // [OFW-4.93 lv2_kernel a:0x800000000016ECC0-0x800000000016ECD8]
            assert_eq!(u16_at(entry, 20), 0, "the high half of a cluster");
            let first = u16_at(entry, 26);
            if parent.is_empty() {
                assert!(![".", ".."].contains(&name.as_str()), "{name} in the root");
            } else if dots_seen < 2 {
                assert_eq!(name, [".", ".."][dots_seen], "the start of {parent}");
                assert_eq!(first, dots[dots_seen], "the cluster of {name} in {parent}");
                // The writer sets this bit in "." and copies the attribute of
                // "." to "..".
                // [OFW-4.93 lv2_kernel a:0x800000000017CA5C-0x800000000017CA70]
                // [OFW-4.93 lv2_kernel a:0x800000000017CB54-0x800000000017CB60]
                assert_ne!(entry[11] & 0x10, 0, "the attribute of {name} in {parent}");
                dots_seen += 1;
                continue;
            }
            let path = match parent {
                "" => name,
                parent => format!("{parent}/{name}"),
            };
            let size = u32_at(entry, 28) as usize;
            let is_directory = entry[11] & 0x10 != 0;
            let content = match (is_directory, first) {
                (true, _) => None,
                (false, 0) => Some(Vec::new()),
                (false, first) => {
                    let mut bytes = self.clusters_from(first);
                    assert_eq!(
                        size.div_ceil(self.cluster_bytes) * self.cluster_bytes,
                        bytes.len(),
                        "the clusters of {path}"
                    );
                    assert!(bytes[size..].iter().all(|&b| b == 0), "the end of {path}");
                    bytes.truncate(size);
                    Some(bytes)
                }
            };
            if let Some(content) = &content {
                assert_eq!(content.len(), size, "the size of {path}");
            }
            found.push(FatEntry {
                path: path.clone(),
                entry: entry.try_into().expect("32 bytes"),
                content,
            });
            if is_directory {
                self.list(&self.clusters_from(first), &path, [first, dots[0]], found);
            }
        }
        panic!("no empty entry ends the directory {parent:?}");
    }
}

/// Whether `short` is a dot entry, or a name that the kernel's conversion of
/// an ASCII path can give. The lookup finds no other ASCII short name.
fn is_short_name(short: &[u8; 11]) -> bool {
    // The ASCII characters that the kernel's table does not change.
    // [OFW-4.93 lv2_kernel a:0x8000000000359370-0x800000000035946F]
    let keeps = |c: u8| {
        matches!(c, b'!' | b'#'..=b')' | b'-' | b'0'..=b'9' | b'@'..=b'Z')
            || matches!(c, b'^'..=b'`' | b'{' | b'}' | b'~')
    };
    let field = |bytes: &[u8]| {
        let end = bytes
            .iter()
            .rposition(|&c| c != b' ')
            .map_or(0, |at| at + 1);
        bytes[..end].iter().all(|&c| keeps(c))
    };
    let dots = short == b".          " || short == b"..         ";
    dots || (short[0] != b' ' && field(&short[..8]) && field(&short[8..]))
}

/// The long name entries before a short entry.
#[derive(Default)]
struct LongName {
    words: Vec<u16>,
    /// The number of the entry that came last.
    number: u8,
    checksum: u8,
}

impl LongName {
    /// Takes the next long name entry.
    ///
    /// After the first entry, each number is 1 less than the number before it.
    fn push(&mut self, entry: &[u8]) {
        // [OFW-4.93 lv2_kernel a:0x8000000000169C90-0x8000000000169CD0]
        let number = entry[0] & 0x3F;
        assert!((1..=20).contains(&number), "long name entry {number}");
        if entry[0] & 0x40 != 0 {
            assert_eq!(self.number, 0, "a second start of a long name");
            self.checksum = entry[13];
        } else {
            assert_eq!(number + 1, self.number, "the order of a long name");
            assert_eq!(entry[13], self.checksum, "the checksum of a long name");
        }
        self.number = number;
        // [OFW-4.93 lv2_kernel a:0x8000000000169D90-0x8000000000169E24]
        let groups = entry[1..11]
            .chunks(2)
            .chain(entry[14..26].chunks(2))
            .chain(entry[28..32].chunks(2));
        let mut words: Vec<u16> = groups.map(|word| u16_at(word, 0)).collect();
        words.append(&mut self.words);
        self.words = words;
    }

    /// The name of the short entry `short`: the long name, or the short name
    /// when no long name entry comes before it.
    fn finish(self, short: &[u8; 11]) -> String {
        if self.words.is_empty() {
            let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim_end().to_owned();
            let (base, extension) = (text(&short[..8]), text(&short[8..]));
            return match extension.as_str() {
                "" => base,
                extension => format!("{base}.{extension}"),
            };
        }
        assert_eq!(self.number, 1, "the last entry of a long name");
        // [OFW-4.93 lv2_kernel a:0x8000000000169BF4-0x8000000000169C2C]
        let mut sum = 0u32;
        for &byte in short {
            sum = ((sum >> 1) + ((sum & 1) << 7) + u32::from(byte)) & 0xFF;
        }
        assert_eq!(u32::from(self.checksum), sum, "the checksum of {short:?}");
        // [OFW-4.93 lv2_kernel a:0x8000000000169DE8-0x8000000000169DF4]
        let end = self.words.iter().position(|&word| word == 0);
        let (name, rest) = self.words.split_at(end.unwrap_or(self.words.len()));
        assert!(
            rest.iter().skip(1).all(|&word| word == 0xFFFF),
            "the fill of a long name"
        );
        assert!(rest.len() < 13, "a long name entry with no character");
        String::from_utf16(name).expect("a long name is Unicode")
    }
}
