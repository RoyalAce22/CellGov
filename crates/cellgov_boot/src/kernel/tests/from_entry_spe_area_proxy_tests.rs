//! The MFC proxy commands that a supervisor program queues in the area of
//! an enabled SPE.

use cellgov_event::UnitId;
use cellgov_exec::{MfcAccess, MfcTranslationError};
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

/// The opcodes of other get commands.
/// [CBEA p:306 s:Appendix D Table D-2] `gets`.
/// [CBEA p:307 s:Appendix D Table D-2] `getf` and `getbs`.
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
fn the_kernels_proxy_command_fills_the_local_store_and_completes_its_tag_group() {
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
    program.push(hypercall(STOP_CALL));

    let rt = program.stopped_runtime();
    // The first word is the SLB entry before the program's store.
    // [CBEA p:229 s:15.10] Q of MFC_CNTL is 0 while a queue holds a command.
    let expected = [0, 0, 0, 1];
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
    let ea = u64::from((ESID_EA << 16) | (KEYED_PAGE << 12));
    let page = rt
        .translate_spu_mfc_address(u64::from(SPU), ea, MfcAccess::Get)
        .unwrap();
    assert_eq!((page.ra, page.entry_writes), (SOURCE, vec![]));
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
    let mut program = Program::with_source();
    program.push([li(10, 0b110), stw(10, PROXY, QUERY_MASK)]);
    program.parameters(GETB, 16, 1, 0x100);
    program.push([lwz(8, PROXY, COMMAND_STATUS)]);
    // Tag group 1 has the command, and tag group 2 has none.
    program.send_load(None, lwz(8, PROXY, TAG_STATUS));
    program.wait_for_tags(0b010);
    program.send_load(None, ld(8, LS, 0x100));
    program.send_load(None, lwz(8, PROBLEM, 0x14));
    program.push(hypercall(STOP_CALL));

    let words = console_words(&program.stopped_runtime());
    let expected = [0, 0b100, 0b010, u64::from(WORDS[0].1), 0x400];
    assert_eq!(words, expected, "{words:x?}");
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
    program.push(hypercall(STOP_CALL));
    let words = console_words(&program.stopped_runtime());
    // The first word is the SLB entry before the program's store.
    assert_eq!(words, [0, 1, 0x200, 1, 0b10, 0x304], "{words:x?}");
}

#[test]
fn a_command_or_an_access_that_the_model_does_not_take_stops_by_its_own_name() {
    use SpuAreaRefusal::{
        PartialRegister, ProxyOpcode, ProxySequence, ProxyTranslation, ProxyUnmodelled, ReadOnly,
        StoreBits, UnknownBits,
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
        (parameters(PUT, 16, 0, 0), status, 0x3014, ProxyOpcode(0x20)),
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
            edited(&[ori(EA, EA, 0xFF0)], &parameters(GET, 32, 0, 0)),
            status,
            0x3014,
            ProxyUnmodelled("its main storage crosses a page"),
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
        (
            vec![],
            stw(27, PROXY, COMMAND_STATUS),
            0x3014,
            PartialRegister,
        ),
        (vec![], stw(27, PROXY, TAG_STATUS), 0x322C, ReadOnly),
        // The local store ends at 0x40000.
        (
            vec![lis(10, 4)],
            stw(10, PROXY, LSA),
            0x3004,
            StoreBits(0x4_0000),
        ),
        (
            vec![],
            lwz(10, PROXY, TAG_STATUS),
            0x322C,
            UnknownBits(0xFFFF_FFFF),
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
