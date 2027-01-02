//! The MFC proxy commands that a supervisor program queues in the area of
//! an enabled SPE.

use cellgov_event::UnitId;
use cellgov_exec::{MfcAccess, MfcTranslationError};
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::hw::mfc_timing::{
    MFC_GET_LINE_TB_SUM, MFC_TAG_WAIT_TB_SUM, MFC_TIMING_RUNS, MFC_TIMING_SIZES,
};
use cellgov_time::tb_to_ticks;

use super::translation::{KEYED, KEYED_PAGE, READ_WRITE, SMALL_PAGE_FLAGS};
use super::*;

/// The offsets of the proxy registers in the page of [`PROXY`].
const LSA: u32 = 0x4;
const ADDRESS: u32 = 0x8;
const COMMAND: u32 = 0x10;
const COMMAND_STATUS: u32 = 0x14;
const QUEUE_STATUS: u32 = 0x104;
const QUERY_TYPE: u32 = 0x204;
const QUERY_MASK: u32 = 0x21C;
const TAG_STATUS: u32 = 0x22C;

/// The page through which the PPE writes the main storage of the commands.
/// The commands name [`KEYED_PAGE`], which only the MFC reaches.
pub(super) const WRITTEN_PAGE: u32 = 0x19;
const SOURCE: u64 = 0x3_0000;

/// r28 holds the effective address of the main storage of a command.
const EA: u32 = 28;

/// The bytes and the opcode of the kernel's command.
/// [OFW-4.93 lv2_kernel a:0x8000000000036E90-0x8000000000036EE4]
const KERNEL_SIZE: u32 = 896;
const GETFS: u32 = 0x4A;
const GET: u32 = 0x40;
const GETB: u32 = 0x41;
const PUT: u32 = 0x20;

/// The opcodes of other commands.
/// [CBEA p:306 s:Appendix D Table D-2] `putfs` and `gets`.
/// [CBEA p:307 s:Appendix D Table D-2] `getf` and `getbs`.
/// [CBEA p:308 s:Appendix D Table D-4] `sndsig`.
const PUTFS: u32 = 0x2A;
const SNDSIG: u32 = 0xA0;
const GETF: u32 = 0x42;
const GETS: u32 = 0x48;
const GETBS: u32 = 0x49;

/// The words that the program writes at the start of the main storage, in
/// the last 8 of the kernel's 896 bytes, and after them.
const WORDS: [(u32, u32); 3] = [
    (0, 0x1234),
    (KERNEL_SIZE - 8, 0x5678),
    (KERNEL_SIZE, 0x1ABC),
];

const EIEIO: u32 = 0x7C00_06AC;

impl Program {
    /// A program whose SPU translates [`EA`] to [`SOURCE`], which holds
    /// [`WORDS`]. It sends one word to the console.
    pub(super) fn with_source() -> Self {
        let mut program = Self::new();
        program.write_slb_entry(0, ESID_EA | SLB_V, SMALL_PAGE_FLAGS);
        for (page, pp) in [(WRITTEN_PAGE, READ_WRITE), (KEYED_PAGE, KEYED)] {
            program.push([
                lis(5, VSID >> 4),
                ori(5, 5, ((VSID & 0xF) << 12) | 1),
                lis(6, (SOURCE >> 16) as u32),
                ori(6, 6, pp),
            ]);
            program.write_entry(page);
        }
        program.push([lis(9, 1), ori(9, 9, WRITTEN_PAGE << 12 & 0xFFFF)]);
        program.push([oris(9, 9, ESID_EA)]);
        for (offset, value) in WORDS {
            program.push([li(10, value), std(10, 9, offset)]);
        }
        program.push([lis(EA, 1), ori(EA, EA, KEYED_PAGE << 12 & 0xFFFF)]);
        program.push([oris(EA, EA, ESID_EA)]);
        program
    }

    /// Stores the parameters of a command in the order of the kernel.
    fn parameters(&mut self, opcode: u32, size: u32, tag: u32, lsa: u32) {
        self.push(parameters(opcode, size, tag, lsa));
    }

    /// Loads the status of the tag groups of `mask` until one is complete,
    /// as the kernel does, and sends it.
    /// [OFW-4.93 lv2_kernel a:0x80000000000365D0-0x80000000000365F8]
    fn wait_for_tags(&mut self, mask: u32) {
        self.push(wait_for_tags(mask));
        self.push(send_r8());
    }
}

/// The stores of a command's opcode, size, tag and local store address.
type Stores = fn(u32, u32, u32, u32) -> Vec<u32>;

fn parameters(opcode: u32, size: u32, tag: u32, lsa: u32) -> Vec<u32> {
    vec![
        li(10, lsa),
        stw(10, PROXY, LSA),
        std(EA, PROXY, ADDRESS),
        EIEIO,
        li(10, 0),
        oris(10, 10, size),
        ori(10, 10, tag),
        SLDI_R10_32,
        ori(10, 10, opcode),
        std(10, PROXY, COMMAND),
    ]
}

/// As [`parameters`], with 32-bit stores only.
///
/// [CBEA p:84 s:8.2] Two 32-bit stores can write the effective address, with the high word first.
fn word_parameters(opcode: u32, size: u32, tag: u32, lsa: u32) -> Vec<u32> {
    vec![
        li(10, lsa),
        stw(10, PROXY, LSA),
        li(10, 0),
        stw(10, PROXY, ADDRESS),
        stw(EA, PROXY, ADDRESS + 4),
        EIEIO,
        lis(10, size),
        ori(10, 10, tag),
        stw(10, PROXY, COMMAND),
        li(10, opcode),
        stw(10, PROXY, COMMAND_STATUS),
    ]
}

fn wait_for_tags(mask: u32) -> Vec<u32> {
    vec![
        li(10, mask),
        stw(10, PROXY, QUERY_MASK),
        EIEIO,
        lwz(8, PROXY, TAG_STATUS),
        // cmpwi r8, 0; beq back to the eieio
        0x2C08_0000,
        0x4182_FFF4,
    ]
}

/// A command, up to the load that queues it.
fn queued(opcode: u32, size: u32) -> Vec<u32> {
    let mut code = parameters(opcode, size, 0, 0);
    code.push(lwz(10, PROXY, COMMAND_STATUS));
    code
}

/// sldi r10, r10, 32
const SLDI_R10_32: u32 = 0x7800_07C6 | (10 << 21) | (10 << 16);

pub(super) fn console_words(rt: &Runtime) -> Vec<u64> {
    let text = rt.hypervisor().console_text();
    let words = text.as_chunks::<8>().0.iter();
    words.map(|word| u64::from_be_bytes(*word)).collect()
}

#[test]
fn the_kernels_proxy_command_fills_the_local_store_and_mfc_dar_and_completes_its_tag_group() {
    const MFC_CNTL_WAIT: u64 = 0x8000_0000_0003_6C38;
    let mut program = Program::with_source();
    program.parameters(GETFS, KERNEL_SIZE, 0, 0);
    program.push([lwz(27, PROXY, COMMAND_STATUS)]);
    // The transfer completes before the end of a hypercall.
    program.at_site(MFC_CNTL_WAIT, ld(30, MFC, 0));
    for loaded in [27, 30] {
        program.push([mr(8, loaded)]);
        program.push(send_r8());
    }
    program.wait_for_tags(1);
    // The class 1 status call copies MFC_DAR to the shadow page.
    program.push([mr(3, 26), li(4, 1)]);
    program.push(hypercall(GET_SPE_INTERRUPT_STATUS));
    program.push([li(27, SHADOW_PAGE << 12), oris(27, 27, ESID_EA)]);
    program.send_load(None, ld(8, 27, 0x620));
    program.push(hypercall(STOP_CALL));

    let rt = program.stopped_runtime();
    let ea = u64::from((ESID_EA << 16) | (KEYED_PAGE << 12));
    // The first word is the SLB entry before the program's store.
    // [CBEA p:229 s:15.10] Q of MFC_CNTL is 0 while a queue holds a command.
    // The command moves seven lines, and MFC_DAR names the last one. That is
    // CellGov's choice; see `cellgov_exec::last_translated_address`.
    let expected = [0, 0, 0, 1, ea + 6 * 0x80];
    let words = console_words(&rt);
    assert_eq!(words, expected, "{words:x?}");

    let mut local_store = vec![0; KERNEL_SIZE as usize + 8];
    for (offset, value) in &WORDS[..2] {
        let at = *offset as usize;
        local_store[at..at + 8].copy_from_slice(&u64::from(*value).to_be_bytes());
    }
    let holders = (0..16)
        .filter_map(|id| rt.registry().get(UnitId::new(id)))
        .filter_map(|unit| unit.read_local_store(0, KERNEL_SIZE + 8).ok())
        .filter(|bytes| *bytes == local_store);
    assert_eq!(holders.count(), 1);

    // The command set R of the page table entry, so a second translation
    // changes no byte of it.
    let page = rt
        .translate_spu_mfc_address(u64::from(SPU), ea, MfcAccess::Get)
        .unwrap();
    assert_eq!((page.ra, page.entry_writes), (SOURCE, vec![]));
}

/// The pages of the two buffers of the save test, with their real addresses.
/// The test loads from [`LOADED`] and saves to [`SAVED`]. The pages of a
/// buffer are next to each other only in the segment.
pub(super) const LOADED: [(u32, u32); 3] = [(0x1A, 0x3_3000), (0x1B, 0x3_1000), (0x1C, 0x3_6000)];
pub(super) const SAVED: [(u32, u32); 3] = [(0x1D, 0x3_8000), (0x1E, 0x3_4000), (0x1F, 0x3_2000)];

/// The offset of each buffer in its first page.
const BUFFER_AT: u32 = 0x800;

/// The size of the kernel's put, and the size and the local store address of
/// the get after it.
/// [OFW-4.93 lv2_kernel a:0x8000000000045104-0x8000000000045180]
const SAVE_SIZE: u32 = 8192;
const CODE_SIZE: u32 = 256;
const CODE_LSA: u32 = 1664;

impl Program {
    /// Puts the effective address of byte `offset` of the page `page` in
    /// `register`.
    pub(super) fn set_address(&mut self, register: u32, page: u32, offset: u32) {
        let at = (page << 12) + offset;
        self.push([
            lis(register, at >> 16),
            ori(register, register, at & 0xFFFF),
        ]);
        self.push([oris(register, register, ESID_EA)]);
    }

    /// Maps the page `page` of the segment. `entry` holds its real address
    /// and the low bits of its page table entry.
    pub(super) fn map_page(&mut self, page: u32, entry: u32) {
        self.push([
            lis(5, VSID >> 4),
            ori(5, 5, ((VSID & 0xF) << 12) | 1),
            lis(6, entry >> 16),
            ori(6, 6, entry & 0xFFFF),
        ]);
        self.write_entry(page);
    }
}

#[test]
fn the_kernels_save_put_and_the_get_after_it_reach_each_page_of_their_main_storage() {
    let mut program = Program::with_source();
    for (page, real) in LOADED.into_iter().chain(SAVED) {
        program.map_page(page, real | READ_WRITE);
    }
    // A word at each side of the two page ends, and one that the kernel's
    // get replaces. The offsets are in the buffer.
    let words = [
        (0, 0x111),
        (CODE_LSA, 0x222),
        (0x7F8, 0x333),
        (0x800, 0x444),
        (0x17F8, 0x555),
        (0x1800, 0x666),
        (SAVE_SIZE - 8, 0x777),
    ];
    for (offset, value) in words {
        let at = BUFFER_AT + offset;
        program.set_address(9, LOADED[0].0 + (at >> 12), at & 0xFFF);
        program.push([li(10, value), std(10, 9, 0)]);
    }
    program.set_address(EA, LOADED[0].0, BUFFER_AT);
    program.push(queued(GET, SAVE_SIZE));
    program.wait_for_tags(1);

    program.set_address(EA, SAVED[0].0, BUFFER_AT);
    program.push(queued(PUT, SAVE_SIZE));
    program.push([lwz(27, PROXY, QUEUE_STATUS)]);
    program.set_address(EA, KEYED_PAGE, 0);
    program.parameters(GETF, CODE_SIZE, 0, CODE_LSA);
    program.push([lwz(10, PROXY, COMMAND_STATUS), lwz(30, PROXY, QUEUE_STATUS)]);
    for loaded in [27, 30] {
        program.push([mr(8, loaded)]);
        program.push(send_r8());
    }
    program.wait_for_tags(1);
    // The registers that the kernel saves, and its store after them.
    // [OFW-4.93 lv2_kernel a:0x8000000000043ADC-0x8000000000043B08]
    for register in [QUEUE_STATUS, QUERY_MASK, QUERY_TYPE, TAG_STATUS] {
        program.send_load(None, lwz(8, PROXY, register));
    }
    program.push([li(10, 0), stw(10, PROXY, QUERY_TYPE)]);
    program.send_load(None, lwz(8, PROXY, QUERY_TYPE));
    program.push(hypercall(STOP_CALL));

    let rt = program.stopped_runtime();
    // The SLB entry before the program's store, and the status of the first
    // wait. Then the queue has 7 free entries of 8 behind each command: the
    // put ends before the program queues the get.
    // [CBEA p:87 s:8.3.2] E is bit 0 of MFC_QStatus, and the free entries are bits 16:31.
    let expected = [0, 1, 7, 7, 1, 0x8000_0008, 1, 0, 1, 0];
    let sent = console_words(&rt);
    assert_eq!(sent, expected, "{sent:x?}");

    let mut loaded = vec![0; SAVE_SIZE as usize];
    for (offset, value) in words {
        let at = offset as usize;
        loaded[at..at + 8].copy_from_slice(&u64::from(value).to_be_bytes());
    }
    let bytes = |real: u32, len: u32| {
        let range = ByteRange::new(GuestAddr::new(u64::from(real)), u64::from(len)).unwrap();
        rt.memory().read(range).unwrap().to_vec()
    };
    let [first, second, third] = SAVED.map(|(_, real)| real);
    let saved = [
        bytes(first + BUFFER_AT, 0x800),
        bytes(second, 0x1000),
        bytes(third, 0x800),
    ];
    assert!(saved.concat() == loaded, "the saved bytes");
    for (real, len) in [(first, BUFFER_AT), (third + 0x800, 0x800)] {
        assert_eq!(bytes(real, len), vec![0; len as usize], "{real:#x}");
    }

    let at = CODE_LSA as usize;
    loaded[at..at + CODE_SIZE as usize].copy_from_slice(&bytes(SOURCE as u32, CODE_SIZE));
    let held = (0..16)
        .filter_map(|id| rt.registry().get(UnitId::new(id)))
        .filter_map(|unit| unit.read_local_store(0, SAVE_SIZE).ok())
        .filter(|bytes| *bytes == loaded);
    assert_eq!(held.count(), 1);

    // The put set R and C of each entry, so a second one changes nothing.
    for (page, _) in SAVED {
        let ea = u64::from((ESID_EA << 16) | (page << 12));
        let page = rt
            .translate_spu_mfc_address(u64::from(SPU), ea, MfcAccess::Put)
            .unwrap();
        assert_eq!(page.entry_writes, vec![], "{ea:#x}");
    }
}

#[test]
fn a_proxy_get_takes_the_declared_time_of_a_get_from_the_spus_own_queue() {
    let i = MFC_TIMING_SIZES.iter().position(|&s| s == 512).unwrap();
    let mut program = Program::with_source();
    program.push(queued(GET, MFC_TIMING_SIZES[i]));
    program.push(hypercall(STOP_CALL));

    let (mut rt, _) = program.start();
    let mut taken = None;
    while taken.is_none() {
        let mut step = rt.step().expect("the program queues its command");
        rt.commit_step(&mut step).unwrap();
        let mut pending = rt.dma_queue().pending();
        taken = pending
            .next()
            .map(|(get, _)| get.completion_time().raw() - rt.time().raw());
    }
    // Each sum of the capture holds one wait for the tag group.
    let sum = u64::from(MFC_GET_LINE_TB_SUM[i] - MFC_TAG_WAIT_TB_SUM);
    assert_eq!(taken, Some(tb_to_ticks(sum, u64::from(MFC_TIMING_RUNS))));
}

#[test]
fn a_get_that_starts_no_spu_shows_its_bytes_in_the_area() {
    for (stores, form) in [
        (parameters as Stores, "64-bit"),
        (word_parameters, "32-bit"),
    ] {
        let mut program = Program::with_source();
        program.push([li(10, 0b110), stw(10, PROXY, QUERY_MASK)]);
        program.push(stores(GETB, 16, 1, 0x100));
        program.push([lwz(8, PROXY, COMMAND_STATUS)]);
        // Tag group 1 has the command, and tag group 2 has none.
        program.send_load(None, lwz(8, PROXY, TAG_STATUS));
        program.wait_for_tags(0b010);
        program.send_load(None, ld(8, LS, 0x100));
        program.send_load(None, lwz(8, PROBLEM, 0x14));
        program.push(hypercall(STOP_CALL));

        let words = console_words(&program.stopped_runtime());
        let expected = [0, 0b100, 0b010, u64::from(WORDS[0].1), 0x400];
        assert_eq!(words, expected, "{form} stores: {words:x?}");
    }
}

#[test]
fn only_the_s_form_of_a_command_starts_the_spu_at_its_next_pc_after_the_transfer() {
    const NPC: u32 = 0x34;
    const STATUS: u32 = 0x24;
    // The first word of the transfer is `stop 0`. The status after it has P
    // and the code 0 [CBEA p:94 s:8.5.2].
    let mut program = Program::with_source();
    program.push([li(10, 0x200), stw(10, PROBLEM, NPC)]);
    program.parameters(GET, 16, 0, 0x200);
    program.push([lwz(27, PROXY, COMMAND_STATUS)]);
    program.wait_for_tags(1);
    program.send_load(None, lwz(8, PROBLEM, NPC));
    // Nothing wrote the local store at 0x300, so an SPU that starts before
    // the transfer completes has no instruction there.
    program.push([li(10, 0x300), stw(10, PROBLEM, NPC)]);
    program.parameters(GETFS, 16, 0, 0x300);
    program.push([lwz(27, PROXY, COMMAND_STATUS)]);
    program.wait_for_tags(1);
    program.send_load(None, lwz(8, PROBLEM, STATUS));
    program.send_load(None, lwz(8, PROBLEM, NPC));
    // The puts read the `stop 0` that the gets wrote.
    program.push([li(10, 0x200), stw(10, PROBLEM, NPC)]);
    for opcode in [PUT, PUTFS] {
        program.parameters(opcode, 16, 0, 0x300);
        program.push([lwz(27, PROXY, COMMAND_STATUS)]);
        program.wait_for_tags(1);
        program.send_load(None, lwz(8, PROBLEM, NPC));
    }
    program.push(hypercall(STOP_CALL));
    let words = console_words(&program.stopped_runtime());
    // The first word is the SLB entry before the program's store.
    let expected = [0, 1, 0x200, 1, 0b10, 0x304, 1, 0x200, 1, 0x204];
    assert_eq!(words, expected, "{words:x?}");
}

#[test]
fn a_command_or_an_access_that_the_model_does_not_take_stops_by_its_own_name() {
    use SpuAreaRefusal::{
        PartialRegister, ProxyLocalStore, ProxyOpcode, ProxySequence, ProxyTranslation,
        ProxyUnmodelled, ReadOnly, StoreBits, UnknownBits,
    };
    let status = lwz(10, PROXY, COMMAND_STATUS);
    let edited = |code: &[u32], more: &[u32]| [code, more].concat();
    // The kernel's command, and then the wait for its tag group.
    let started = edited(&queued(GETFS, KERNEL_SIZE), &wait_for_tags(1));
    let segment = MfcTranslationError::Segment { ea: 0x5000_0000 };
    // 32 bytes to the local store address 0x3_0000 | `low`.
    let at_lsa = |low: u32| {
        edited(
            &parameters(GET, 32, 0, 0),
            &[
                lis(10, 3),
                ori(10, 10, low),
                stw(10, PROXY, LSA),
                std(EA, PROXY, ADDRESS),
                li(10, 0),
                oris(10, 10, 32),
                SLDI_R10_32,
                ori(10, 10, GET),
                std(10, PROXY, COMMAND),
            ],
        )
    };
    let cases = [
        (
            parameters(SNDSIG, 4, 0, 0),
            status,
            0x3014,
            ProxyOpcode(0xA0),
        ),
        // A put of bytes that nothing wrote, from the first of them.
        (
            parameters(PUT, 16, 0, 0),
            status,
            0x3014,
            ProxyLocalStore(0),
        ),
        (
            edited(&[std(27, LS, 0)], &parameters(PUT, 16, 0, 0)),
            status,
            0x3014,
            ProxyLocalStore(8),
        ),
        // A put to a page that takes no store.
        (
            edited(
                &[
                    std(27, LS, 0),
                    std(27, LS, 8),
                    li(EA, SHADOW_PAGE << 12),
                    oris(EA, EA, ESID_EA),
                ],
                &parameters(PUT, 16, 0, 0),
            ),
            status,
            0x3014,
            ProxyTranslation(MfcTranslationError::Protection {
                ea: u64::from((ESID_EA << 16) | (SHADOW_PAGE << 12)),
            }),
        ),
        // A second command needs its own parameters.
        (queued(GET, 16), status, 0x3014, ProxySequence),
        // Each other get command queues too.
        (queued(GETF, 16), status, 0x3014, ProxySequence),
        (queued(GETS, 16), status, 0x3014, ProxySequence),
        (queued(GETBS, 16), status, 0x3014, ProxySequence),
        // The command word follows the local store address.
        (
            vec![stw(27, PROXY, LSA), std(27, PROXY, COMMAND)],
            status,
            0x3014,
            ProxySequence,
        ),
        (
            parameters(GET, 0, 0, 0),
            status,
            0x3014,
            ProxyUnmodelled("its size is 0"),
        ),
        (
            edited(
                &[li(EA, 0), oris(EA, EA, 0x5000)],
                &parameters(GET, 16, 0, 0),
            ),
            status,
            0x3014,
            ProxyTranslation(segment),
        ),
        (
            // From the last 16 bytes of the page before one with no entry.
            edited(&[ori(EA, EA, 0x1FF0)], &parameters(GET, 32, 0, 0)),
            status,
            0x3014,
            ProxyTranslation(MfcTranslationError::NotFound {
                ea: u64::from((ESID_EA << 16) | ((WRITTEN_PAGE + 1) << 12)),
            }),
        ),
        // A command that ends with its page queues, so the next load finds
        // no parameters.
        (
            edited(&[ori(EA, EA, 0xFE0)], &queued(GET, 32)),
            status,
            0x3014,
            ProxySequence,
        ),
        // The program's own page of the SPU's local store.
        (
            edited(&[mr(EA, LS)], &parameters(GET, 16, 0, 0x100)),
            status,
            0x3014,
            ProxyUnmodelled("its main storage is in the area of an SPU"),
        ),
        // From the last 16 bytes of the local store.
        (
            at_lsa(0xFFF0),
            status,
            0x3014,
            ProxyUnmodelled("it runs past the end of the local store"),
        ),
        // A command that ends with the local store queues.
        (
            edited(&at_lsa(0xFFE0), &[status]),
            status,
            0x3014,
            ProxySequence,
        ),
        (
            edited(&[li(10, 1), std(10, MFC, 0)], &parameters(GET, 16, 0, 0)),
            status,
            0x3014,
            ProxyUnmodelled("MFC_CNTL holds the queue suspended or purged"),
        ),
        // [CBEA p:227 s:15.10] A queue in the purge state takes no command.
        (
            edited(
                &[li(10, 0), ori(10, 10, 0x8000), std(10, MFC, 0)],
                &parameters(GET, 16, 0, 0),
            ),
            status,
            0x3014,
            ProxyUnmodelled("MFC_CNTL holds the queue suspended or purged"),
        ),
        // A suspend and a purge while the queue holds a command.
        (queued(GET, 16), std(27, MFC, 0), 0x2_3000, StoreBits(1)),
        (
            edited(&[li(11, 0), ori(11, 11, 0x8000)], &queued(GET, 16)),
            std(11, MFC, 0),
            0x2_3000,
            StoreBits(0x8000),
        ),
        // The word of the opcode with no parameter before it.
        (
            vec![stw(27, PROXY, COMMAND_STATUS)],
            status,
            0x3014,
            ProxySequence,
        ),
        // [CBEA p:80 s:8.1.4] One 32-bit store writes the size with the tag.
        (vec![], sth(27, PROXY, COMMAND), 0x3010, PartialRegister),
        (
            vec![],
            lwz(10, PROXY, ADDRESS),
            0x3008,
            UnknownBits(0xFFFF_FFFF),
        ),
        (vec![], stw(27, PROXY, TAG_STATUS), 0x322C, ReadOnly),
        (vec![], stw(27, PROXY, QUEUE_STATUS), 0x3104, ReadOnly),
        // Each request for a query. With none, no tag group sets T of the
        // class 2 status [CBEA p:89 s:8.4.1].
        (vec![], stw(27, PROXY, QUERY_TYPE), 0x3204, StoreBits(1)),
        (
            vec![li(10, 2)],
            stw(10, PROXY, QUERY_TYPE),
            0x3204,
            StoreBits(2),
        ),
        // The local store ends at 0x40000.
        (
            vec![lis(10, 4)],
            stw(10, PROXY, LSA),
            0x3004,
            StoreBits(0x4_0000),
        ),
        // The command that started the SPU consumed its parameters.
        (started, status, 0x3014, ProxySequence),
    ];
    for (setup, access, offset, refusal) in cases {
        let mut program = Program::with_source();
        program.push([li(27, 1)]);
        program.push(setup);
        let at = program.last(access);
        let cause = SpeAreaCause::Refused(refusal);
        let expected = stop(cause, at, 0x4_0000 + offset, None);
        assert_eq!(program.run().stop, expected, "{refusal}");
    }
}
