//! The repository: the key-value tree lv1 keeps for each partition, the
//! encoding of its key words, and the nodes whose values a source gives.
//!
//! A read names a partition and four raw key words. Text fields pack
//! their bytes from the high end of the word, as the big-endian `memcpy`
//! in Linux's helpers does. An index adds to the word.

use super::partition::{LPAR_ID_GAME_OS, LPAR_ID_PME};
use super::spe::LOGICAL_SPE_TYPE_0_CAPTURE;

/// The partition and the four raw words of a repository read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RepositoryKey {
    /// The partition the read names, from r3.
    pub lpar: u64,
    /// The first key word, from r4.
    pub n1: u64,
    /// The second key word, from r5.
    pub n2: u64,
    /// The third key word, from r6.
    pub n3: u64,
    /// The fourth key word, from r7.
    pub n4: u64,
}

/// Up to 8 bytes of `text`, from the high byte of the word down.
const fn pack(text: &[u8]) -> u64 {
    let mut word = 0u64;
    let mut i = 0;
    while i < text.len() && i < 8 {
        word |= (text[i] as u64) << (56 - 8 * i);
        i += 1;
    }
    word
}

/// The first key word: up to 4 bytes of `text` in the low word, plus
/// `index`.
///
/// Source: Linux `arch/powerpc/platforms/ps3/repository.c`,
/// `make_first_field`, which also sets the vendor id to 0.
pub const fn first_field(text: &[u8], index: u64) -> u64 {
    (pack(text) >> 32).wrapping_add(index)
}

/// A later key word: up to 8 bytes of `text`, plus `index`.
///
/// Source: Linux `arch/powerpc/platforms/ps3/repository.c`,
/// `make_field`.
pub const fn field(text: &[u8], index: u64) -> u64 {
    pack(text).wrapping_add(index)
}

impl RepositoryKey {
    /// The key words as text, joined by `.`, with the trailing zero words
    /// left out.
    ///
    /// A word renders as follows:
    /// - its name bytes from the high end, then `+` and the index that the
    ///   low bytes after the name hold, when that index is not 0;
    /// - `0` for a zero word;
    /// - `0x` and its hex digits, when its high byte is not a name byte.
    ///
    /// A name byte is an ASCII letter, a digit or `_`. A first word with a
    /// vendor id in its high half renders in hex. The raw words stay the
    /// key: two words can render alike, for example the name `0x1` and the
    /// number 1.
    pub fn path(&self) -> String {
        let first = if self.n1 >> 32 == 0 {
            word_text(&self.n1.to_be_bytes()[4..])
        } else {
            format!("{:#x}", self.n1)
        };
        let mut words = vec![self.n2, self.n3, self.n4];
        while words.last() == Some(&0) {
            words.pop();
        }
        std::iter::once(first)
            .chain(words.into_iter().map(|w| word_text(&w.to_be_bytes())))
            .collect::<Vec<_>>()
            .join(".")
    }
}

impl std::fmt::Display for RepositoryKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "lpar {} {}", self.lpar, self.path())
    }
}

/// One key word as text, from its big-endian `bytes`: see
/// [`RepositoryKey::path`].
fn word_text(bytes: &[u8]) -> String {
    let value = |part: &[u8]| part.iter().fold(0u64, |acc, b| acc << 8 | u64::from(*b));
    let word = value(bytes);
    if word == 0 {
        return "0".to_string();
    }
    let name_len = bytes
        .iter()
        .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
        .count();
    if name_len == 0 {
        return format!("{word:#x}");
    }
    let name: String = bytes[..name_len].iter().map(|b| char::from(*b)).collect();
    let index = value(&bytes[name_len..]);
    if index == 0 {
        name
    } else {
        format!("{name}+{index}")
    }
}

/// Where the two values of a node come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeSource {
    /// A repository dump on a psdevwiki page.
    PsdevwikiDump {
        /// The page's citation alias. The workspace citation schema maps
        /// the alias to the page's one archived snapshot.
        alias: &'static str,
        /// The page section that holds the dump.
        section: &'static str,
    },
    /// A console capture that read the first value back from the running
    /// kernel's memory.
    ///
    /// The kernel keeps only the first value of the read, so the capture
    /// does not observe the second: see [`SecondValue::Unobserved`].
    ConsoleCapture {
        /// The capture's ID in the microtest suite.
        capture: &'static str,
        /// The kernel address whose doubleword the capture read.
        address: u64,
    },
    /// A console capture that read a doubleword that the running kernel
    /// computed from the low 32 bits of the first value.
    ///
    /// The capture observes neither the high 32 bits of the first value nor
    /// the second value. Such a node has [`SecondValue::Unobserved`], so
    /// only a read site that discards both gets an answer.
    ComputedCapture {
        /// The capture's ID in the microtest suite.
        capture: &'static str,
        /// The kernel address whose doubleword the capture read.
        address: u64,
    },
    /// A console capture that read both values from the node in lv1's
    /// repository, through a read-only peek of lv1 memory.
    Lv1NodeCapture {
        /// The capture's ID in the microtest suite.
        capture: &'static str,
        /// The lv1 address of the node's first value on the captured
        /// console.
        address: u64,
    },
    /// A console capture of the low byte of the first value, with the lv1
    /// code that writes the node. The captured program got the byte from
    /// the running kernel through a system call.
    ///
    /// The capture observes neither the rest of the first value nor the
    /// second value. The lv1 code gives both, so such a node has
    /// [`SecondValue::Given`].
    SyscallCapture {
        /// The capture's ID in the microtest suite.
        capture: &'static str,
        /// The offset of the byte in the capture's result.
        offset: u64,
    },
    /// The low byte of the first value, from a private backup of the
    /// reference console's system controller EEPROM, with the lv1 code
    /// that writes the node.
    ///
    /// CellGov does not hold the backup, which can be older than the
    /// captures. The lv1 code gives the rest of the first value and the
    /// second value, so such a node has [`SecondValue::Given`].
    EepromBackup {
        /// The offset of the byte in the EEPROM.
        offset: u64,
    },
}

impl NodeSource {
    /// The class of the source: `psdevwiki`, `console` or `backup`.
    pub fn class(&self) -> &'static str {
        match self {
            Self::PsdevwikiDump { .. } => "psdevwiki",
            Self::ConsoleCapture { .. }
            | Self::ComputedCapture { .. }
            | Self::Lv1NodeCapture { .. }
            | Self::SyscallCapture { .. } => "console",
            Self::EepromBackup { .. } => "backup",
        }
    }

    /// The locator of the source: the citation alias of a psdevwiki page,
    /// the ID of a console capture, or `eeprom_backup`, which names no file
    /// that CellGov holds.
    pub fn citation(&self) -> &'static str {
        match self {
            Self::PsdevwikiDump { alias, .. } => alias,
            Self::ConsoleCapture { capture, .. }
            | Self::ComputedCapture { capture, .. }
            | Self::Lv1NodeCapture { capture, .. }
            | Self::SyscallCapture { capture, .. } => capture,
            Self::EepromBackup { .. } => "eeprom_backup",
        }
    }

    /// The part of the source that holds the value.
    ///
    /// The text has one of these forms, where each number is `0x` and 16
    /// hex digits:
    ///
    /// - the page section of a psdevwiki dump;
    /// - the address that a console capture read;
    /// - `offset:` and the result offset of a syscall capture;
    /// - `offset:` and the EEPROM offset of a backup byte.
    ///
    /// The reference database indexes a section that starts with `0x` as a
    /// firmware address, so an offset needs the prefix.
    pub fn section(&self) -> Option<String> {
        match self {
            Self::PsdevwikiDump { section, .. } => Some((*section).to_string()),
            Self::ConsoleCapture { address, .. }
            | Self::ComputedCapture { address, .. }
            | Self::Lv1NodeCapture { address, .. } => Some(format!("{address:#018x}")),
            Self::SyscallCapture { offset, .. } | Self::EepromBackup { offset } => {
                Some(format!("offset:{offset:#018x}"))
            }
        }
    }
}

/// A place in a kernel that makes a repository read.
///
/// Kernel code addresses differ between firmware versions, so a site
/// names the firmware of its kernel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadSite {
    /// The firmware version of the kernel that holds the site, such as
    /// `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `sc`.
    pub sc: u64,
    /// The link register at the `sc`: the return address into the
    /// function that called the read wrapper.
    pub lr: u64,
}

/// The second value of a node, which a successful read returns in r5.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecondValue {
    /// The source gives the value.
    Given(u64),
    /// The source does not observe the value.
    Unobserved {
        /// The read sites whose code does not read the second value
        /// back. A static analysis of the kernel shows this for each site.
        discarded_by: &'static [ReadSite],
    },
}

impl SecondValue {
    /// The r5 of a read at the firmware version `firmware` whose `sc` is
    /// at `sc` and whose link register is `lr`.
    ///
    /// An unobserved value gives 0 only at a site of `discarded_by` with
    /// the same firmware, `sc` and `lr`. At each other site it gives
    /// `None`.
    pub fn at(&self, firmware: &str, sc: u64, lr: u64) -> Option<u64> {
        match self {
            Self::Given(v2) => Some(*v2),
            Self::Unobserved { discarded_by } => discarded_by
                .iter()
                .any(|site| site.firmware == firmware && site.sc == sc && site.lr == lr)
                .then_some(0),
        }
    }
}

/// A repository node, its two values and the firmware CellGov serves them to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RepositoryNode {
    /// The read that names the node.
    pub key: RepositoryKey,
    /// The first value, which a successful read returns in r4.
    pub v1: u64,
    /// The second value, which a successful read returns in r5.
    pub v2: SecondValue,
    /// The firmware versions CellGov serves the values to, ascending, such
    /// as `"4.93"`. A read at any other firmware does not match the node.
    /// The values can come from a source of another firmware: the
    /// psdevwiki dump is of 3.41.
    pub firmware: &'static [&'static str],
    /// The source of both values.
    pub source: NodeSource,
}

/// The repository dump of psdevwiki's "Repository Nodes" page
/// [PS3DEVWIKI-REPO s:3.41_GameOS].
///
/// The dump lists each node as its four key words and its two values. It
/// records no partition.
const GAME_OS_341_DUMP: NodeSource = NodeSource::PsdevwikiDump {
    alias: "PS3DEVWIKI-REPO",
    section: "3.41_GameOS",
};

/// The firmware whose kernel boots CellGov serves the psdevwiki dump's
/// values to.
///
/// The dump is of firmware 3.41, which no logged boot is. No source gives
/// the values for 1.50, 1.94 or 3.70. At [`CAPTURE_FIRMWARE`], the reference
/// console's captures and EEPROM backup give each value that the boot reads.
const DUMP_FIRMWARE_BEFORE_4_93: &[&str] = &["1.50", "1.94", "3.70"];

/// The console capture of the 4.93 kernel's boot repository record, on
/// the reference console.
///
/// The kernel stores the values of its boot repository reads in one
/// record at [`BOOT_RECORD_4_93`]
/// [OFW-4.93 lv2_kernel a:0x800000000000CBD4-0x800000000000CD4C]. The
/// capture read each doubleword back through the CFW's lv2 peek.
pub const BOOT_RECORD_CAPTURE: &str = "lv2_repository_boot_nodes";

/// The address of the 4.93 kernel's boot repository record.
pub const BOOT_RECORD_4_93: u64 = 0x8000_0000_0037_a5a0;

/// The firmware of [`BOOT_RECORD_CAPTURE`], [`DEBUG_SUPPORT_CAPTURE`],
/// [`FLASH_EXT_CAPTURE`], [`HW_CONFIG_CAPTURE`], [`LIST_CAPTURE`],
/// [`PRODUCT_MODE_CAPTURE`], [`BUS_CAPTURE`], [`STORAGE_BUS_CAPTURE`] and
/// [`LOGICAL_SPE_TYPE_0_CAPTURE`].
const CAPTURE_FIRMWARE: &[&str] = &["4.93"];

/// The value at offset `offset` of the 4.93 boot record, as
/// [`BOOT_RECORD_CAPTURE`] read it.
const fn captured(offset: u64) -> NodeSource {
    NodeSource::ConsoleCapture {
        capture: BOOT_RECORD_CAPTURE,
        address: BOOT_RECORD_4_93 + offset,
    }
}

/// The `sc` of the 4.93 kernel's repository read wrapper
/// [OFW-4.93 lv2_kernel a:0x800000000000CE3C]. Every read whose value the
/// boot repository record keeps goes through it.
///
/// The wrapper stores the first value through its third argument and the
/// second through its fourth. The README of [`BOOT_RECORD_CAPTURE`] gives
/// the analysis.
pub const READ_WRAPPER_SC_4_93: u64 = 0x8000_0000_0000_ce3c;

/// The boot read whose wrapper call returns to `lr` in the 4.93 kernel.
///
/// Each such caller is a leaf accessor. It passes a stack slot as the
/// wrapper's fourth argument and does not load that slot again.
const fn boot_read_4_93(lr: u64) -> ReadSite {
    ReadSite {
        firmware: "4.93",
        sc: READ_WRAPPER_SC_4_93,
        lr,
    }
}

/// The `sc` of the 4.93 kernel's repository read helper for the two SPU
/// counts [OFW-4.93 lv2_kernel a:0x8000000000010D68].
pub const SPU_COUNT_READ_SC_4_93: u64 = 0x8000_0000_0001_0d68;

/// The address of the two count words at the start of the 4.93 kernel's
/// array of type 0 logical SPE objects.
///
/// The high word is `bi.spun`, and the low word is `bi.spursvn` less
/// `bi.spun`.
///
/// Facts: `topic:lv1.repository.spu_counts`.
pub const SPU_COUNT_WORDS_4_93: u64 = 0x8000_0000_003d_e0c8;

/// One of the two SPU counts at 4.93: the `bi` node `name` of the GameOS
/// partition.
///
/// The reads at `discarded_by` do not load the second value, and their
/// caller uses only the low 32 bits of the first.
///
/// Facts: `topic:lv1.repository.spu_counts`.
const fn spu_count(name: &[u8], v1: u64, discarded_by: &'static [ReadSite]) -> RepositoryNode {
    node(
        LPAR_ID_GAME_OS,
        [first_field(b"bi", 0), field(name, 0), 0, 0],
        v1,
        unobserved(discarded_by),
        CAPTURE_FIRMWARE,
        NodeSource::ComputedCapture {
            capture: LOGICAL_SPE_TYPE_0_CAPTURE,
            address: SPU_COUNT_WORDS_4_93,
        },
    )
}

/// The SPU count read whose helper call returns to `lr` in the 4.93 kernel.
const fn spu_count_read_4_93(lr: u64) -> ReadSite {
    ReadSite {
        firmware: "4.93",
        sc: SPU_COUNT_READ_SC_4_93,
        lr,
    }
}

/// The console capture of lpar 1's `ss.param.debug.support` node.
///
/// The capture reads the node in lv1's repository, on the reference
/// console at firmware 4.93. Its README gives the method.
pub const DEBUG_SUPPORT_CAPTURE: &str = "lv1_repository_debug_support";

/// The lv1 address of the first value of the node that
/// [`DEBUG_SUPPORT_CAPTURE`] read.
const DEBUG_SUPPORT_V1_ADDRESS: u64 = 0x0076_3d58;

/// The console capture of lpar 1's `sys.flash.ext` node in lv1's
/// repository, on the reference console at firmware 4.93. Its README
/// gives the method.
pub const FLASH_EXT_CAPTURE: &str = "lv1_repository_flash";

/// The lv1 address of the first value of the node that
/// [`FLASH_EXT_CAPTURE`] read.
const FLASH_EXT_V1_ADDRESS: u64 = 0x0068_8d78;

/// The console capture of lpar 1's `sys.hw.config` node in lv1's
/// repository, on the reference console at firmware 4.93. Its README
/// gives the method.
pub const HW_CONFIG_CAPTURE: &str = "lv1_repository_hw_config";

/// The lv1 address of the first value of the node that
/// [`HW_CONFIG_CAPTURE`] read.
const HW_CONFIG_V1_ADDRESS: u64 = 0x0068_9678;

/// The console capture of the whole list of lpar 1's repository in lv1,
/// on the reference console at firmware 4.93. Its README gives the
/// method.
pub const LIST_CAPTURE: &str = "lv1_repository_list";

/// The lv1 address of the first value of `ss.param.update.status`, as
/// [`LIST_CAPTURE`] read it.
const UPDATE_STATUS_V1_ADDRESS: u64 = 0x0076_3e58;

/// The console capture of the product mode that system call 873 gives a
/// game process, on the reference console at firmware 4.93.
///
/// The kernel answers with the low byte of the first value of lpar 1's
/// `ss.param.product.mode`. A failed read answers 0xff too, and
/// [`LIST_CAPTURE`] shows that the node exists.
///
/// Facts: `topic:lv1.repository.product_mode`.
pub const PRODUCT_MODE_CAPTURE: &str = "lv2_ss_product_mode";

/// The offset of the product mode byte in the result of
/// [`PRODUCT_MODE_CAPTURE`].
const PRODUCT_MODE_OFFSET: u64 = 8;

/// The offset in the system controller's EEPROM of the byte that lv1's
/// update manager writes to `ss.param.hddcopy.mode`
/// [OFW-4.93 lv1 a:0x532068].
///
/// Facts: `topic:lv1.repository.eeprom_flags`.
const HDDCOPY_MODE_EEPROM_OFFSET: u64 = 0x4_8c42;

/// The EEPROM offset of the byte that lv1's update manager writes to
/// `ss.param.fself.control` [OFW-4.93 lv1 a:0x532070].
///
/// Facts: `topic:lv1.repository.eeprom_flags`.
const FSELF_CONTROL_EEPROM_OFFSET: u64 = 0x4_8c06;

/// The EEPROM offset of the byte that lv1's update manager writes to
/// `ss.param.recover.mode` [OFW-4.93 lv1 a:0x532048].
///
/// Facts: `topic:lv1.repository.eeprom_flags`.
const RECOVER_MODE_EEPROM_OFFSET: u64 = 0x4_8c61;

/// The console capture of lpar 1's bus nodes in lv1's repository, on the
/// reference console at firmware 4.93. Its README gives the method.
pub const BUS_CAPTURE: &str = "lv1_repository_bus";

/// The console capture of lpar 1's bus 4 `id` and `type` nodes in lv1's
/// repository, on the reference console at firmware 4.93. Its README
/// gives the method.
pub const STORAGE_BUS_CAPTURE: &str = "lv1_repository_storage_bus";

/// A node of lpar 1's bus `bus` whose last three key words are `n`.
///
/// [`BUS_CAPTURE`] read the node's two values at the lv1 addresses
/// `address` and `address` + 8.
const fn bus_node(bus: u64, n: [u64; 3], v1: u64, v2: u64, address: u64) -> RepositoryNode {
    bus_node_of(BUS_CAPTURE, bus, n, v1, v2, address)
}

/// A node of lpar 1's bus `bus` whose last three key words are `n`.
///
/// `capture` read the node's two values at the lv1 addresses `address`
/// and `address` + 8.
const fn bus_node_of(
    capture: &'static str,
    bus: u64,
    n: [u64; 3],
    v1: u64,
    v2: u64,
    address: u64,
) -> RepositoryNode {
    node(
        LPAR_ID_PME,
        [first_field(b"bus", bus), n[0], n[1], n[2]],
        v1,
        SecondValue::Given(v2),
        CAPTURE_FIRMWARE,
        NodeSource::Lv1NodeCapture { capture, address },
    )
}

/// The second value of a node whose capture does not observe it. The reads
/// at `discarded_by` discard it.
const fn unobserved(discarded_by: &'static [ReadSite]) -> SecondValue {
    SecondValue::Unobserved { discarded_by }
}

const fn node(
    lpar: u64,
    n: [u64; 4],
    v1: u64,
    v2: SecondValue,
    firmware: &'static [&'static str],
    source: NodeSource,
) -> RepositoryNode {
    RepositoryNode {
        key: RepositoryKey {
            lpar,
            n1: n[0],
            n2: n[1],
            n3: n[2],
            n4: n[3],
        },
        v1,
        v2,
        firmware,
        source,
    }
}

/// The 4.93 node `ss.param.<third>.<fourth>` that lv1's update manager
/// writes from the EEPROM byte at `offset`.
///
/// The reference console's byte is 0xFF for each node of this kind. lv1
/// writes the zero-extended byte as v1 and 0 as v2.
///
/// Facts: `topic:lv1.repository.eeprom_flags`.
const fn eeprom_node(third: &[u8], fourth: &[u8], offset: u64) -> RepositoryNode {
    node(
        LPAR_ID_PME,
        [
            first_field(b"ss", 0),
            field(b"param", 0),
            field(third, 0),
            field(fourth, 0),
        ],
        0xff,
        SecondValue::Given(0),
        CAPTURE_FIRMWARE,
        NodeSource::EepromBackup { offset },
    )
}

/// The served nodes that the repository tables hold, ascending by key and
/// then by firmware. [`UNLOGGED_NODES`] holds the others.
///
/// At a firmware whose kernel boot the repository read log holds, that
/// boot reads each node of the firmware. The 1.50, 1.94 and 3.70 boots
/// stop before their first read, so no logged boot reads their nodes.
/// Two nodes with one key name no firmware in common.
///
/// The psdevwiki dump records no partition. CellGov keys a `bi` node
/// under [`LPAR_ID_GAME_OS`], the partition the dump comes from and the
/// partition the kernel names.
///
/// Facts: `topic:lv1.partition.4_93_kernel_s_bus_searches`,
/// `topic:lv1.partition.4_93_kernel_s_device_handlers`,
/// `topic:lv1.partition.4_93_kernel_s_system_node_reads`.
pub const NODES: &[RepositoryNode] = &[
    // `be.0.clock`: the time base frequency. The kernel reads it with a 0
    // second word and keeps it at offset 0xb0 of its boot record
    // [OFW-4.93 lv2_kernel a:0x800000000000CD14].
    node(
        LPAR_ID_PME,
        [first_field(b"be", 0), 0, field(b"clock", 0), 0],
        0x04c1_a6c0,
        unobserved(&[boot_read_4_93(0x8000_0000_0000_c85c)]),
        CAPTURE_FIRMWARE,
        captured(0xb0),
    ),
    // `bus.<n>.id` for n = 0, 2, 3, 4: the bus id. The storage bus search
    // reads it.
    bus_node(0, [field(b"id", 0), 0, 0], 0, 0, 0x0068_9f78),
    // `bus.<n>.type` for n = 0 to 4: the bus type. The bus search and the
    // storage bus search read it.
    bus_node(0, [field(b"type", 0), 0, 0], 3, 0, 0x0068_9ff8),
    // `bus.1.dev.<n>.id`: the device id.
    bus_node(1, [field(b"dev", 0), field(b"id", 0), 0], 0, 0, 0x0068_a1f8),
    // `bus.1.dev.0.intr.0`: the first interrupt node of device 0.
    bus_node(
        1,
        [field(b"dev", 0), field(b"intr", 0), 0],
        2,
        0,
        0x0068_a2f8,
    ),
    // `bus.1.dev.<n>.type`: the device type.
    bus_node(
        1,
        [field(b"dev", 0), field(b"type", 0), 0],
        3,
        0,
        0x0068_a278,
    ),
    // `bus.1.dev.1.id`: the device id of device 1.
    bus_node(1, [field(b"dev", 1), field(b"id", 0), 0], 1, 0, 0x0068_a378),
    // `bus.1.dev.1.intr.<i>` for i = 0, 1: the interrupt nodes of device 1.
    bus_node(
        1,
        [field(b"dev", 1), field(b"intr", 0), 0],
        3,
        0x10,
        0x0068_a478,
    ),
    bus_node(
        1,
        [field(b"dev", 1), field(b"intr", 1), 0],
        4,
        0x0a,
        0x0068_a4f8,
    ),
    // `bus.1.dev.1.reg.<r>.data` and `.type` for r = 0, 1: the register
    // regions of device 1. v1 of a region's data is its address, and v2
    // its size.
    bus_node(
        1,
        [field(b"dev", 1), field(b"reg", 0), field(b"data", 0)],
        0x0301_0000,
        0x0001_0000,
        0x0068_a5f8,
    ),
    bus_node(
        1,
        [field(b"dev", 1), field(b"reg", 0), field(b"type", 0)],
        3,
        0,
        0x0068_a578,
    ),
    bus_node(
        1,
        [field(b"dev", 1), field(b"reg", 1), field(b"data", 0)],
        0x0381_0000,
        0x0001_0000,
        0x0068_a6f8,
    ),
    bus_node(
        1,
        [field(b"dev", 1), field(b"reg", 1), field(b"type", 0)],
        4,
        0,
        0x0068_a678,
    ),
    // `bus.1.dev.1.type`; see `bus.1.dev.<n>.type` above.
    bus_node(
        1,
        [field(b"dev", 1), field(b"type", 0), 0],
        4,
        0,
        0x0068_a3f8,
    ),
    // `bus.1.dev.2.id`: the device id of device 2.
    bus_node(1, [field(b"dev", 2), field(b"id", 0), 0], 2, 0, 0x0068_a778),
    // The interrupt nodes and the register regions of device 2.
    bus_node(
        1,
        [field(b"dev", 2), field(b"intr", 0), 0],
        3,
        0x11,
        0x0068_a878,
    ),
    bus_node(
        1,
        [field(b"dev", 2), field(b"intr", 1), 0],
        4,
        0x0b,
        0x0068_a8f8,
    ),
    bus_node(
        1,
        [field(b"dev", 2), field(b"reg", 0), field(b"data", 0)],
        0x0302_0000,
        0x0001_0000,
        0x0068_a9f8,
    ),
    bus_node(
        1,
        [field(b"dev", 2), field(b"reg", 0), field(b"type", 0)],
        3,
        0,
        0x0068_a978,
    ),
    bus_node(
        1,
        [field(b"dev", 2), field(b"reg", 1), field(b"data", 0)],
        0x0382_0000,
        0x0001_0000,
        0x0068_aaf8,
    ),
    bus_node(
        1,
        [field(b"dev", 2), field(b"reg", 1), field(b"type", 0)],
        4,
        0,
        0x0068_aa78,
    ),
    // `bus.1.dev.2.type`; see `bus.1.dev.<n>.type` above.
    bus_node(
        1,
        [field(b"dev", 2), field(b"type", 0), 0],
        4,
        0,
        0x0068_a7f8,
    ),
    // `bus.1.dev.3.id` and `.intr.0`: the device id and the first
    // interrupt node of device 3.
    bus_node(1, [field(b"dev", 3), field(b"id", 0), 0], 3, 0, 0x0068_ab78),
    bus_node(
        1,
        [field(b"dev", 3), field(b"intr", 0), 0],
        5,
        0x2f,
        0x0068_ac78,
    ),
    // `bus.1.dev.3.type`; see `bus.1.dev.<n>.type` above.
    bus_node(
        1,
        [field(b"dev", 3), field(b"type", 0), 0],
        6,
        0,
        0x0068_abf8,
    ),
    // `bus.1.id`: the bus id.
    bus_node(1, [field(b"id", 0), 0, 0], 1, 0x0400_0102, 0x0068_acf8),
    // `bus.1.num_dev`: the number of devices on the bus.
    bus_node(1, [field(b"num_dev", 0), 0, 0], 4, 0, 0x0068_adf8),
    // `bus.1.type`; see `bus.<n>.type` above.
    bus_node(1, [field(b"type", 0), 0, 0], 4, 0, 0x0068_ad78),
    // `bus.2.id`; see `bus.<n>.id` above.
    bus_node(2, [field(b"id", 0), 0, 0], 2, 0, 0x0068_ae78),
    // `bus.2.type`; see `bus.<n>.type` above.
    bus_node(2, [field(b"type", 0), 0, 0], 1, 0, 0x0068_aef8),
    // `bus.3.id`; see `bus.<n>.id` above.
    bus_node(3, [field(b"id", 0), 0, 0], 3, 0, 0x0068_aff8),
    // `bus.3.type`; see `bus.<n>.type` above.
    bus_node(3, [field(b"type", 0), 0, 0], 2, 0, 0x0068_b078),
    // `bus.4.id`; see `bus.<n>.id` above.
    bus_node_of(
        STORAGE_BUS_CAPTURE,
        4,
        [field(b"id", 0), 0, 0],
        4,
        0,
        0x0069_4278,
    ),
    // `bus.4.type`; see `bus.<n>.type` above. The storage bus search stops
    // at bus 4.
    bus_node_of(
        STORAGE_BUS_CAPTURE,
        4,
        [field(b"type", 0), 0, 0],
        5,
        0,
        0x0069_42f8,
    ),
    // `plat.id`: the platform id, 8 bytes of text. The kernel keeps it at
    // offset 0xa8 of its boot record [OFW-4.93 lv2_kernel a:0x800000000000CD08].
    node(
        LPAR_ID_PME,
        [first_field(b"plat", 0), field(b"id", 0), 0, 0],
        0x436f_6b47_3131_0000,
        unobserved(&[boot_read_4_93(0x8000_0000_0000_c8d0)]),
        CAPTURE_FIRMWARE,
        captured(0xa8),
    ),
    // `ss.param.debug.support`: all-ones on a retail unit, as the
    // reference console is.
    node(
        LPAR_ID_PME,
        [
            first_field(b"ss", 0),
            field(b"param", 0),
            field(b"debug", 0),
            field(b"support", 0),
        ],
        0xffff_ffff_ffff_ffff,
        SecondValue::Given(0xffff_ffff_ffff_ffff),
        CAPTURE_FIRMWARE,
        NodeSource::Lv1NodeCapture {
            capture: DEBUG_SUPPORT_CAPTURE,
            address: DEBUG_SUPPORT_V1_ADDRESS,
        },
    ),
    // `ss.param.hddcopy.mode`: 0xff is the mode that lv1's log calls off.
    // The kernel keeps only the low byte of v1.
    eeprom_node(b"hddcopy", b"mode", HDDCOPY_MODE_EEPROM_OFFSET),
    // `ss.param.product.mode`: 0xff on a unit that is not in product mode.
    // The reference console is not in product mode.
    node(
        LPAR_ID_PME,
        [
            first_field(b"ss", 0),
            field(b"param", 0),
            field(b"product", 0),
            field(b"mode", 0),
        ],
        0xff,
        SecondValue::Given(0),
        CAPTURE_FIRMWARE,
        NodeSource::SyscallCapture {
            capture: PRODUCT_MODE_CAPTURE,
            offset: PRODUCT_MODE_OFFSET,
        },
    ),
    // `ss.param.update.status`. The kernel keeps only the low byte of v1.
    node(
        LPAR_ID_PME,
        [
            first_field(b"ss", 0),
            field(b"param", 0),
            field(b"update", 0),
            field(b"status", 0),
        ],
        0xff,
        SecondValue::Given(0),
        CAPTURE_FIRMWARE,
        NodeSource::Lv1NodeCapture {
            capture: LIST_CAPTURE,
            address: UPDATE_STATUS_V1_ADDRESS,
        },
    ),
    // `sys.flash.ext`. The kernel keeps only v1. On the reference console,
    // bit 1 of v1 is set, so the boot does not read `sys.flash.boot`.
    node(
        LPAR_ID_PME,
        [
            first_field(b"sys", 0),
            field(b"flash", 0),
            field(b"ext", 0),
            0,
        ],
        0xfe,
        SecondValue::Given(0),
        CAPTURE_FIRMWARE,
        NodeSource::Lv1NodeCapture {
            capture: FLASH_EXT_CAPTURE,
            address: FLASH_EXT_V1_ADDRESS,
        },
    ),
    // `sys.hw.config`. No read site loads v2.
    node(
        LPAR_ID_PME,
        [
            first_field(b"sys", 0),
            field(b"hw", 0),
            field(b"config", 0),
            0,
        ],
        0x4e00_ffff_0203_bc3c,
        SecondValue::Given(0),
        CAPTURE_FIRMWARE,
        NodeSource::Lv1NodeCapture {
            capture: HW_CONFIG_CAPTURE,
            address: HW_CONFIG_V1_ADDRESS,
        },
    ),
    // `bi.pu` at index 0: the logical PU id. Linux reads it in
    // `ps3_repository_read_pu_id`.
    node(
        LPAR_ID_GAME_OS,
        [first_field(b"bi", 0), field(b"pu", 0), 0, 0],
        1,
        SecondValue::Given(0),
        DUMP_FIRMWARE_BEFORE_4_93,
        GAME_OS_341_DUMP,
    ),
    // The same node at 4.93: the kernel keeps it at offset 0x18 of its boot
    // record [OFW-4.93 lv2_kernel a:0x800000000000CC78].
    node(
        LPAR_ID_GAME_OS,
        [first_field(b"bi", 0), field(b"pu", 0), 0, 0],
        1,
        unobserved(&[boot_read_4_93(0x8000_0000_0000_caf8)]),
        CAPTURE_FIRMWARE,
        captured(0x18),
    ),
    // `bi.pu.<id>.rm_addr` for PU id 1: the base of the real mode memory.
    // Linux `ps3_repository_read_mm_info` reads no node for it and sets
    // the base to 0.
    node(
        LPAR_ID_GAME_OS,
        [
            first_field(b"bi", 0),
            field(b"pu", 0),
            1,
            field(b"rm_addr", 0),
        ],
        0,
        SecondValue::Given(0),
        DUMP_FIRMWARE_BEFORE_4_93,
        GAME_OS_341_DUMP,
    ),
    // The same node at 4.93: the kernel keeps it at offset 0x30 of its boot
    // record [OFW-4.93 lv2_kernel a:0x800000000000CC64-0x800000000000CC80].
    node(
        LPAR_ID_GAME_OS,
        [
            first_field(b"bi", 0),
            field(b"pu", 0),
            1,
            field(b"rm_addr", 0),
        ],
        0,
        unobserved(&[boot_read_4_93(0x8000_0000_0000_ca0c)]),
        CAPTURE_FIRMWARE,
        captured(0x30),
    ),
    // `bi.pu.<id>.rm_size` for PU id 1: the size of the real mode memory.
    // Linux reads it in `ps3_repository_read_rm_size`.
    node(
        LPAR_ID_GAME_OS,
        [
            first_field(b"bi", 0),
            field(b"pu", 0),
            1,
            field(b"rm_size", 0),
        ],
        0x0100_0000,
        SecondValue::Given(0),
        DUMP_FIRMWARE_BEFORE_4_93,
        GAME_OS_341_DUMP,
    ),
    // The same node at 4.93: the kernel keeps it at offset 0x38 of its boot
    // record [OFW-4.93 lv2_kernel a:0x800000000000CC64-0x800000000000CC80].
    node(
        LPAR_ID_GAME_OS,
        [
            first_field(b"bi", 0),
            field(b"pu", 0),
            1,
            field(b"rm_size", 0),
        ],
        0x0800_0000,
        unobserved(&[boot_read_4_93(0x8000_0000_0000_ca38)]),
        CAPTURE_FIRMWARE,
        captured(0x38),
    ),
    // `bi.pun`: the number of logical PUs in the partition. Linux reads it
    // in `ps3_repository_read_num_pu`.
    node(
        LPAR_ID_GAME_OS,
        [first_field(b"bi", 0), field(b"pun", 0), 0, 0],
        1,
        SecondValue::Given(0),
        DUMP_FIRMWARE_BEFORE_4_93,
        GAME_OS_341_DUMP,
    ),
    // The same node at 4.93: the kernel keeps it at offset 0x10 of its boot
    // record [OFW-4.93 lv2_kernel a:0x800000000000CC1C].
    node(
        LPAR_ID_GAME_OS,
        [first_field(b"bi", 0), field(b"pun", 0), 0, 0],
        1,
        unobserved(&[boot_read_4_93(0x8000_0000_0000_cba4)]),
        CAPTURE_FIRMWARE,
        captured(0x10),
    ),
    // `bi.rgntotal`: the total size of the partition's memory regions. The
    // kernel keeps it at offset 0x68 of its boot record
    // [OFW-4.93 lv2_kernel a:0x800000000000CD00].
    node(
        LPAR_ID_GAME_OS,
        [first_field(b"bi", 0), field(b"rgntotal", 0), 0, 0],
        0x0f9a_0000,
        unobserved(&[boot_read_4_93(0x8000_0000_0000_c94c)]),
        CAPTURE_FIRMWARE,
        captured(0x68),
    ),
    // `bi.spun`: the number of physical SPUs reserved for the partition.
    // Linux reads it in `ps3_repository_read_num_spu_reserved`. The 3.41
    // dump gives the same value, with a second value of 0
    // [PS3DEVWIKI-REPO s:3.41_GameOS].
    spu_count(b"spun", 6, &[spu_count_read_4_93(0x8000_0000_0001_0e38)]),
    // `bi.spursvn`: the number of SPU resource reservations. Linux reads it
    // in `ps3_repository_read_num_spu_resource_id`. The 3.41 dump gives the
    // same value, with a second value of 0 [PS3DEVWIKI-REPO s:3.41_GameOS].
    spu_count(b"spursvn", 7, &[spu_count_read_4_93(0x8000_0000_0001_0de8)]),
];

/// The nodes that CellGov serves to a logged firmware whose logged boot
/// does not read them, ascending by key.
///
/// The logged boot ends before the kernel reads these nodes. The repository
/// tables under `docs/reference/lv1/` hold only nodes that a logged boot
/// reads. When a new log holds a read of one of these nodes, move the node
/// to [`NODES`].
pub const UNLOGGED_NODES: &[RepositoryNode] = &[
    // `ss.param.fself.control`: the kernel keeps only the low byte of v1
    // [OFW-4.93 lv2_kernel a:0x8000000000050BDC-0x8000000000050C00].
    eeprom_node(b"fself", b"control", FSELF_CONTROL_EEPROM_OFFSET),
    // `ss.param.recover.mode`: the kernel tests v1 for 0xff
    // [OFW-4.93 lv2_kernel a:0x8000000000050F44-0x8000000000050F84].
    eeprom_node(b"recover", b"mode", RECOVER_MODE_EEPROM_OFFSET),
];

/// Every node that CellGov serves: [`NODES`], then [`UNLOGGED_NODES`].
pub fn served_nodes() -> impl Iterator<Item = &'static RepositoryNode> {
    NODES.iter().chain(UNLOGGED_NODES)
}

/// The node `key` names at the firmware version `firmware`, or `None`
/// when no source gives its values for that firmware.
pub fn lookup(key: &RepositoryKey, firmware: &str) -> Option<&'static RepositoryNode> {
    served_nodes().find(|node| node.key == *key && node.firmware.contains(&firmware))
}

/// The r3 of a read whose key names no node: `LV1_NO_ENTRY` (-6) with
/// 0x1E in the high word.
///
/// lv1's lookup returns it when the walk finds no node of the key
/// [OFW-4.93 lv1 a:0x2E3D38-0x2E3D40] [OFW-4.93 lv1 a:0x2E3E9C-0x2E3EB8].
/// r4 and r5 are 0.
///
/// Facts: `hcall:read_repository_node`.
pub const NO_NODE_R3: u64 = 0x0000_001E_FFFF_FFFA;

/// A walk of the whole repository list of a partition, and the buses whose
/// nodes its capture keeps.
///
/// The capture keeps every node of the buses from `first_bus` to
/// `last_bus` of `lpar`. A key of those buses that the capture does not
/// hold names no node. The capture shows nothing about any other key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RepositoryWalk {
    /// The capture's ID in the microtest suite.
    pub capture: &'static str,
    /// The partition whose repository the walk read.
    pub lpar: u64,
    /// The lowest bus index whose nodes the capture keeps.
    pub first_bus: u64,
    /// The highest bus index whose nodes the capture keeps.
    pub last_bus: u64,
}

impl RepositoryWalk {
    /// Whether `key` is a key of `lpar` whose first key word is `bus`
    /// with an index from `first_bus` to `last_bus`.
    pub fn covers(&self, key: &RepositoryKey) -> bool {
        let bus = key.n1.wrapping_sub(first_field(b"bus", 0));
        key.lpar == self.lpar && (self.first_bus..=self.last_bus).contains(&bus)
    }
}

/// The walk of [`BUS_CAPTURE`].
///
/// The walk went from the first dummy node of lpar 1's list to the list's
/// last node, and the capture keeps every node of buses 0 to 3.
pub const BUS_WALK: RepositoryWalk = RepositoryWalk {
    capture: BUS_CAPTURE,
    lpar: LPAR_ID_PME,
    first_bus: 0,
    last_bus: 3,
};

/// A key that a walk of the whole repository of a partition found no node
/// for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AbsentNode {
    /// The key that names no node.
    pub key: RepositoryKey,
    /// The firmware versions whose read CellGov answers with
    /// [`NO_NODE_R3`], ascending.
    pub firmware: &'static [&'static str],
    /// The walk whose capture shows that the key names no node. The walk
    /// must cover the key.
    pub walk: RepositoryWalk,
}

/// A key of lpar 1's bus `bus` whose last three key words are `n`, which
/// [`BUS_WALK`] found no node for.
const fn absent_bus_node(bus: u64, n: [u64; 3]) -> AbsentNode {
    AbsentNode {
        key: RepositoryKey {
            lpar: LPAR_ID_PME,
            n1: first_field(b"bus", bus),
            n2: n[0],
            n3: n[1],
            n4: n[2],
        },
        firmware: CAPTURE_FIRMWARE,
        walk: BUS_WALK,
    }
}

/// Each key that a logged kernel boot reads and that a walk of the whole
/// repository found no node for, ascending by key.
///
/// Each key is a key of a bus that [`BUS_WALK`] covers, and the capture
/// does not hold it. The key names no node on the reference console.
///
/// Facts: `topic:lv1.partition.4_93_kernel_s_device_handlers`.
pub const ABSENT_NODES: &[AbsentNode] = &[
    // `bus.1.dev.1.intr.2`: the read that ends the interrupt loop of
    // device 1.
    absent_bus_node(1, [field(b"dev", 1), field(b"intr", 2), 0]),
    // `bus.1.dev.1.reg.2.type`: the read that ends the region loop of
    // device 1.
    absent_bus_node(1, [field(b"dev", 1), field(b"reg", 2), field(b"type", 0)]),
    // The same two reads for device 2.
    absent_bus_node(1, [field(b"dev", 2), field(b"intr", 2), 0]),
    absent_bus_node(1, [field(b"dev", 2), field(b"reg", 2), field(b"type", 0)]),
    // `bus.1.dev.3.reg.0.type`: the region read of device 3.
    absent_bus_node(1, [field(b"dev", 3), field(b"reg", 0), field(b"type", 0)]),
];

/// The absent key `key` at the firmware version `firmware`, or `None` when
/// no walk shows that the key names no node at that firmware.
pub fn lookup_absent(key: &RepositoryKey, firmware: &str) -> Option<&'static AbsentNode> {
    ABSENT_NODES
        .iter()
        .find(|absent| absent.key == *key && absent.firmware.contains(&firmware))
}

#[cfg(test)]
#[path = "tests/repository/repository_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/repository/repository_path_tests.rs"]
mod path_tests;

#[cfg(test)]
#[path = "tests/repository/repository_console_tests.rs"]
mod console_tests;

#[cfg(test)]
#[path = "tests/repository/repository_second_value_tests.rs"]
mod second_value_tests;

#[cfg(test)]
#[path = "tests/repository/repository_read_site_tests.rs"]
mod read_site_tests;

#[cfg(test)]
#[path = "tests/repository/repository_spu_count_tests.rs"]
mod spu_count_tests;

#[cfg(test)]
#[path = "tests/repository/repository_debug_support_tests.rs"]
mod debug_support_tests;

#[cfg(test)]
#[path = "tests/repository/repository_flash_ext_tests.rs"]
mod flash_ext_tests;

#[cfg(test)]
#[path = "tests/repository/repository_hw_config_tests.rs"]
mod hw_config_tests;

#[cfg(test)]
#[path = "tests/repository/repository_update_status_tests.rs"]
mod update_status_tests;

#[cfg(test)]
#[path = "tests/repository/repository_bus_tests.rs"]
mod bus_tests;

#[cfg(test)]
#[path = "tests/repository/repository_storage_bus_tests.rs"]
mod storage_bus_tests;

#[cfg(test)]
#[path = "tests/repository/repository_storage_bus_4_tests.rs"]
mod storage_bus_4_tests;

#[cfg(test)]
#[path = "tests/repository/repository_bus_device_tests.rs"]
mod bus_device_tests;

#[cfg(test)]
#[path = "tests/repository/repository_device_1_tests.rs"]
mod device_1_tests;

#[cfg(test)]
#[path = "tests/repository/repository_walk_tests.rs"]
mod walk_tests;
