//! Loads and stores of a supervisor program through the pages that
//! `write_htab_entry` maps to a physical SPU's area.

use std::collections::BTreeMap;

use cellgov_core::{Runtime, SpuAreaRefusal};
use cellgov_lv1::{EventReceivePort, InterruptChange};
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_DR, SLB_VALID};
use cellgov_ps3_abi::lv1::call::{
    CLEAR_SPE_INTERRUPT_STATUS, CONSTRUCT_LOGICAL_SPE, CONSTRUCT_VIRTUAL_ADDRESS_SPACE,
    DESTRUCT_LOGICAL_SPE, ENABLE_LOGICAL_SPE, GET_SPE_INTERRUPT_STATUS,
    SELECT_VIRTUAL_ADDRESS_SPACE, WRITE_HTAB_ENTRY,
};
use cellgov_ps3_abi::lv1::io_irq_outlet::GAME_OS_IO_IRQ_OUTLETS;
use cellgov_ps3_abi::lv1::spe::game_os_spe_call;

use super::page_table::{
    hypercall, li, lis, mr, ori, oris, send_r8, vas_id, ESID_EA, STOP_CALL, VSID,
};
use super::*;
use crate::kernel::from_entry::{run_started_kernel, start_kernel, Threads};
use crate::kernel::{KernelRun, SpeAreaAccess, SpeAreaCause};

/// The physical SPU of each test, and the real address of its area.
const SPU: u32 = 3;
const AREA: u64 = 0x200_0008_0000;

/// The `sc` of the kernel's type 0 constructs.
const TYPE_0_SC: u64 = 0x8000_0000_0003_56DC;

/// The pages of the area that the program maps, by offset in the area. Page
/// n of the list is at page n + 1 of the segment, and register [`LS`] + n
/// holds its effective address.
const PAGES: [u32; 6] = [0, 0x4_4000, 0x6_3000, 0x6_4000, 0x6_1000, 0x4_3000];
const LS: u32 = 18;
const PROBLEM: u32 = 19;
const MFC: u32 = 20;
const CONTROL: u32 = 21;
const SLB: u32 = 22;
const PROXY: u32 = 23;

/// The I and G bits and the PP value 2 of a page table entry's second
/// doubleword.
const INHIBITED_READ_WRITE: u32 = 0x2A;

/// The page of the segment that maps the SPE's shadow page, after those of
/// [`PAGES`].
const SHADOW_PAGE: u32 = PAGES.len() as u32 + 1;

/// The M bit and the PP value 3 of a page table entry's second doubleword.
const MEMORY_READ_ONLY: u32 = 0x13;

fn d_form(opcode: u32, rt: u32, base: u32, offset: u32) -> u32 {
    (opcode << 26) | (rt << 21) | (base << 16) | offset
}
fn lwz(rt: u32, base: u32, offset: u32) -> u32 {
    d_form(32, rt, base, offset)
}
fn stw(rt: u32, base: u32, offset: u32) -> u32 {
    d_form(36, rt, base, offset)
}
fn ld(rt: u32, base: u32, offset: u32) -> u32 {
    d_form(58, rt, base, offset)
}
fn std(rt: u32, base: u32, offset: u32) -> u32 {
    d_form(62, rt, base, offset)
}

/// A program that runs on from [`ENTRY`], with single instructions at the
/// addresses of the kernel.
struct Program {
    code: Vec<u32>,
    sites: BTreeMap<u64, u32>,
}

impl Program {
    fn next(&self) -> u64 {
        ENTRY + 4 * self.code.len() as u64
    }

    fn push(&mut self, code: impl IntoIterator<Item = u32>) {
        self.code.extend(code);
    }

    /// Runs `insn` at the kernel address `site` and comes back. r31 holds
    /// the return address, because a hypercall does not keep LR.
    fn at_site(&mut self, site: u64, insn: u32) {
        // bl next; mflr r31; addi r31, r31, 12
        self.push([0x4800_0005, 0x7FE8_02A6, 0x3BFF_000C]);
        let to_site = site.wrapping_sub(self.next()) as u32 & 0x03FF_FFFC;
        self.push([0x4800_0000 | to_site]);
        // The access; mtlr r31; blr
        let site_code = [insn, 0x7FE8_03A6, 0x4E80_0020];
        self.sites.extend((site..).step_by(4).zip(site_code));
    }

    /// Runs the load `insn` of r8 at `site`, or in line, and sends r8.
    fn send_load(&mut self, site: Option<u64>, insn: u32) {
        match site {
            Some(site) => self.at_site(site, insn),
            None => self.push([insn]),
        }
        self.push(send_r8());
    }

    fn elf(&self) -> Vec<u8> {
        let mut words = self.code.clone();
        if let Some((&last, _)) = self.sites.last_key_value() {
            words.resize(((last - ENTRY) / 4 + 1) as usize, 0);
        }
        for (&at, &insn) in &self.sites {
            words[((at - ENTRY) / 4) as usize] = insn;
        }
        kernel_elf(&words)
    }

    /// Constructs the next type 0 logical SPE of the kernel's boot, at the
    /// kernel's `sc`.
    fn construct(&mut self) {
        self.push([
            li(3, 12),
            li(4, 12),
            li(5, 12),
            li(6, 12),
            li(7, 12),
            li(8, vas_id()),
            li(9, 0),
            li(11, CONSTRUCT_LOGICAL_SPE as u32),
        ]);
        self.at_site(TYPE_0_SC, SC_1);
    }

    /// Enables the last constructed SPE on [`SPU`], and writes the entry of
    /// each page of [`PAGES`] and of [`SHADOW_PAGE`]. The construct's r6 is
    /// the area's address, its r8 is the shadow page's address, and its r9
    /// is the SPE's id.
    fn enable_and_map(&mut self) {
        self.push([mr(25, 6), mr(29, 8), mr(26, 9), mr(3, 26), li(4, SPU)]);
        self.push(hypercall(ENABLE_LOGICAL_SPE));
        for (n, page) in (1..).zip(PAGES) {
            self.push([
                // addis r6, r25, high
                0x3C00_0000 | (6 << 21) | (25 << 16) | (page >> 16),
                // addi r6, r6, low
                0x3800_0000 | (6 << 21) | (6 << 16) | (page & 0xFFFF),
                ori(6, 6, INHIBITED_READ_WRITE),
                lis(5, VSID >> 4),
                ori(5, 5, ((VSID & 0xF) << 12) | 1),
            ]);
            self.write_entry(n);
        }
        self.push([
            mr(6, 29),
            ori(6, 6, MEMORY_READ_ONLY),
            lis(5, VSID >> 4),
            ori(5, 5, ((VSID & 0xF) << 12) | 1),
        ]);
        self.write_entry(SHADOW_PAGE);
    }

    /// Writes r5 and r6 to the entry of page `n` of the segment.
    fn write_entry(&mut self, n: u32) {
        self.push([li(3, 0), li(4, ((VSID ^ n) & 0x7FF) * 8)]);
        self.push(hypercall(WRITE_HTAB_ENTRY));
    }

    /// Appends `access` and then a stop, and returns the address of
    /// `access`.
    fn last(&mut self, access: u32) -> u64 {
        let at = self.next();
        self.push([access]);
        self.push(hypercall(STOP_CALL));
        at
    }

    /// Selects the 4.93 kernel's address space, maps the segment and the
    /// area's pages, and turns data translation on.
    fn new() -> Self {
        let mut program = Self {
            code: vec![li(3, 0), li(4, 2), lis(5, 0x1014), SLDI_R5_32],
            sites: BTreeMap::new(),
        };
        program.push(hypercall(CONSTRUCT_VIRTUAL_ADDRESS_SPACE));
        program.push([li(3, vas_id())]);
        program.push(hypercall(SELECT_VIRTUAL_ADDRESS_SPACE));
        // slbmte r13, r12: ESID 0xC, valid, entry 0; VSID 0x123.
        program.push([
            li(12, 0),
            oris(12, 12, ESID_EA | (SLB_VALID >> 16) as u32),
            lis(13, VSID >> 4),
            ori(13, 13, (VSID & 0xF) << 12),
            0x7C00_0324 | (13 << 21) | (12 << 11),
        ]);
        program.construct();
        program.enable_and_map();
        for (register, n) in (LS..).zip(1..=PAGES.len() as u32) {
            program.push([li(register, n << 12), oris(register, register, ESID_EA)]);
        }
        // mfmsr r8; mtmsrd r9; isync
        program.push([
            0x7C00_00A6 | (8 << 21),
            ori(9, 8, MSR_DR as u32),
            0x7C00_0164 | (9 << 21),
            0x4C00_012C,
        ]);
        program
    }

    /// Runs the program from [`Self::start`].
    fn run(&self) -> KernelRun {
        let (mut rt, threads) = self.start();
        run_started_kernel(&mut rt, "4.93", threads)
    }

    /// The program at its entry, with a port at each lower object id that
    /// the kernel's boot holds before its first type 0 construct.
    fn start(&self) -> (Runtime, Threads) {
        let (mut rt, threads) = start_kernel(&self.elf(), "4.93", 10_000).unwrap();
        let first = game_os_spe_call("4.93", TYPE_0_SC).unwrap().id;
        for id in GAME_OS_IO_IRQ_OUTLETS[0].first_object_id..first {
            let port = InterruptChange::PortConstructed(EventReceivePort::new(id));
            rt.apply_hypervisor_change_unchecked(port.into());
        }
        (rt, threads)
    }
}

/// The offsets of the SLB registers in the page of [`SLB`].
const SLB_INDEX: u32 = 0x108;
const SLB_ESID: u32 = 0x110;
const SLB_INVALIDATE_ENTRY: u32 = 0x120;

/// The high half of the word of V in `SLB_ESID`.
const SLB_V: u32 = (SLB_VALID >> 16) as u32;

/// The offsets of `SPU_PrivCntl` and `SPU_LSLR` in the page of [`CONTROL`].
const PRIV_CNTL: u32 = 0x40;
const STORAGE_LIMIT: u32 = 0x58;

#[path = "from_entry_spe_area_command_tests.rs"]
mod command;

#[path = "from_entry_spe_area_control_tests.rs"]
mod control;
use control::{EXTRA, EXTRA_PAGE};

#[path = "from_entry_spe_area_translation_tests.rs"]
mod translation;

#[path = "from_entry_spe_area_interrupt_tests.rs"]
mod interrupt;

#[path = "from_entry_spe_area_proxy_tests.rs"]
mod proxy;

#[path = "from_entry_spe_area_run_tests.rs"]
mod run;

/// The stop at `offset` of the area, by the instruction at `pc`.
fn stop(cause: SpeAreaCause, pc: u64, offset: u64, ea: Option<u64>) -> KernelRunStop {
    KernelRunStop::SpeArea(SpeAreaAccess {
        cause,
        thread: 0,
        pc: Some(pc),
        spu: u64::from(SPU),
        offset,
        real: AREA + offset,
        ea,
    })
}

#[test]
fn the_kernels_loads_get_the_local_store_and_the_registers_of_the_spu() {
    const KERNEL: u64 = 0x8000_0000_0000_0000;
    let mut program = Program::new();
    program.push([lis(10, 0x1234), ori(10, 10, 0x5678), stw(10, LS, 0x104)]);
    program.send_load(None, lwz(8, LS, 0x104));
    // The run state and the MFC queues, as the kernel's function at
    // 0x36B90 reads them.
    program.send_load(Some(KERNEL + 0x3_6BD0), lwz(8, PROBLEM, 0x24));
    program.send_load(Some(KERNEL + 0x3_6C38), ld(8, MFC, 0));
    program.push([li(10, 1), std(10, MFC, 0)]);
    program.send_load(Some(KERNEL + 0x3_6C70), ld(8, MFC, 0));
    // sldi r10, r10, 32 of 8, and the purge bit.
    program.push([
        li(10, 8),
        0x7800_07C6 | (10 << 21) | (10 << 16),
        ori(10, 10, 0x8000),
        std(10, MFC, 0),
    ]);
    program.send_load(Some(KERNEL + 0x3_6CAC), ld(8, MFC, 0));
    program.push([li(10, 0), std(10, MFC, 0)]);
    program.send_load(Some(KERNEL + 0x3_6CCC), ld(8, MFC, 0));
    // The mailbox, the next PC and the configuration.
    program.send_load(None, lwz(8, PROBLEM, 0x14));
    program.push([li(10, 0x100), stw(10, PROBLEM, 0xC)]);
    program.send_load(None, lwz(8, PROBLEM, 0x14));
    program.push([li(10, 0x100), stw(10, PROBLEM, 0x34)]);
    program.send_load(None, lwz(8, PROBLEM, 0x34));
    program.push([li(10, 0), stw(10, PROBLEM, 0x1C)]);
    program.push([li(10, 3), std(10, CONTROL, 0x78)]);
    program.send_load(Some(KERNEL + 0x3_7204), ld(8, CONTROL, 0x78));
    program.push(hypercall(STOP_CALL));

    let run = program.run();
    assert!(
        matches!(run.stop, KernelRunStop::Refused(HypercallRefusal::Unmodelled { number, .. })
            if number == STOP_CALL),
        "{:x?} {:x?}",
        run.stop,
        run.thread0
    );
    let words: Vec<u64> = run
        .console
        .as_chunks::<8>()
        .0
        .iter()
        .map(|word| u64::from_be_bytes(*word))
        .collect();
    // In the capture `spu_raw_lifecycle`, word 38 gives the status, words
    // 39 and 41 the mailbox status, and word 33 the configuration. A
    // stopped SPU's SPU_NPC reads back the address where it starts
    // [CBEA p:95 s:8.5.3]. The MFC words are Q, Ss and Ps
    // [CBEA p:228 s:15.10] [CBEA p:229 s:15.10].
    let expected = [
        0x1234_5678,
        0,
        0x4000,
        0x4300,
        0x300_4000,
        0x4000,
        0x400,
        0x300,
        0x100,
        3,
    ];
    assert_eq!(words, expected, "{words:x?}");
}

/// The offsets of the channel access registers in the page of [`CONTROL`].
const INDEX: u32 = 0x60;
const COUNT: u32 = 0x68;
const DATA: u32 = 0x70;

#[test]
fn the_kernels_channel_stores_read_back_through_the_selected_channel() {
    let mut program = Program::new();
    // The index and the count that lv1's reset leaves.
    // Facts: `hw.spu.area_reset.channel_index`,
    // `hw.spu.area_reset.channel_counts`.
    program.send_load(None, ld(8, CONTROL, INDEX));
    program.send_load(None, ld(8, CONTROL, COUNT));
    // The stores of the kernel's function at 0x36B90, in its order.
    // [OFW-4.93 lv2_kernel a:0x8000000000036D18-0x8000000000036E50]
    let counts = [
        (0, 0),
        (3, 0),
        (4, 0),
        (24, 0),
        (25, 0),
        (27, 0),
        (29, 0),
        (9, 1),
        (23, 1),
        (28, 1),
        (30, 1),
        (21, 16),
    ];
    let data = [0, 1, 3, 4, 24, 25, 27, 29];
    let stores = counts.map(|(channel, count)| (channel, COUNT, count));
    let stores: Vec<_> = stores
        .into_iter()
        .chain(data.map(|channel| (channel, DATA, 0)))
        .collect();
    for &(channel, half, value) in &stores {
        program.push([li(10, channel), std(10, CONTROL, INDEX)]);
        program.push([li(10, value), std(10, CONTROL, half)]);
    }
    for &(channel, half, _) in &stores {
        program.push([li(10, channel), std(10, CONTROL, INDEX)]);
        program.send_load(None, ld(8, CONTROL, half));
    }
    program.push(hypercall(STOP_CALL));

    let run = program.run();
    assert!(
        matches!(run.stop, KernelRunStop::Refused(HypercallRefusal::Unmodelled { number, .. })
            if number == STOP_CALL),
        "{:x?}",
        run.stop
    );
    let words: Vec<u64> = run
        .console
        .as_chunks::<8>()
        .0
        .iter()
        .map(|word| u64::from_be_bytes(*word))
        .collect();
    let mut expected = vec![30, 1];
    expected.extend(stores.iter().map(|&(.., value)| u64::from(value)));
    assert_eq!(words, expected, "{words:x?}");
}

/// The stop of the load at `pc` of the doubleword at `offset` in the shadow
/// page, where the answer of `hypercall` left `what`.
fn unsourced_stop(pc: u64, offset: u64, hypercall: u64, what: &'static str) -> KernelRunStop {
    KernelRunStop::Unsourced {
        thread: 0,
        pc: Some(pc),
        ea: u64::from(ESID_EA << 16 | SHADOW_PAGE << 12) + offset,
        real: cellgov_lv1::SHADOW_STORAGE_BASE + offset,
        origin: cellgov_mem::UnsourcedOrigin { hypercall, what },
    }
}

#[test]
fn a_clear_of_an_enabled_spes_status_reaches_the_spu_and_the_shadow_page() {
    const SHADOW: u32 = 30;
    let mut program = Program::new();
    program.push([
        li(SHADOW, SHADOW_PAGE << 12),
        oris(SHADOW, SHADOW, ESID_EA),
        li(27, 0),
    ]);
    let clear = |program: &mut Program, class, bits| {
        program.push([mr(3, 26), li(4, class), li(5, bits), li(6, 0)]);
        program.push(hypercall(CLEAR_SPE_INTERRUPT_STATUS));
    };
    // The low words that the console's status calls gave for a mailbox that
    // is empty: class 0 of a new Raw SPU, class 2 of a new one, and class 2
    // after a clear of each bit.
    let path = cellgov_micro_suite::required_capture!("spu_raw_lifecycle", "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    let console = payload.as_chunks::<4>().0;
    let [class_0, class_2, after_clear] =
        [30, 77, 55].map(|word: usize| u64::from(u32::from_be_bytes(console[word])));
    // The class and r5 of each clear, then the status after it.
    let empty = [(0, 0, class_0), (2, 0, class_2), (2, 0x10, after_clear)];
    // [CBEA p:273 s:21.7] A 0 leaves its bit.
    let queued = [(2, 0x1, after_clear), (2, 0x10, 0), (2, 0, 0), (1, 0, 0)];
    let rows = [&empty[..], &queued].concat();
    for (row, &(class, bits, _)) in rows.iter().enumerate() {
        if row == empty.len() {
            program.push([stw(27, PROBLEM, 0xC)]);
        }
        clear(&mut program, class, bits);
        program.push([mr(8, 3)]);
        program.push(send_r8());
        program.send_load(None, ld(8, SHADOW, 0x140 + 8 * class));
    }
    let at = program.last(ld(8, SHADOW, 0x620));

    let run = program.run();
    let left = unsourced_stop(at, 0x620, CLEAR_SPE_INTERRUPT_STATUS, "a copy of MFC_DAR");
    assert_eq!(run.stop, left);
    let words: Vec<u64> = run
        .console
        .as_chunks::<8>()
        .0
        .iter()
        .map(|word| u64::from_be_bytes(*word))
        .collect();
    let expected: Vec<u64> = rows.iter().flat_map(|&(.., status)| [0, status]).collect();
    assert_eq!(words, expected, "{words:x?}");
}

#[test]
fn the_status_call_of_an_enabled_spe_gives_the_consoles_words_and_fills_the_shadow_page() {
    const SHADOW: u32 = 30;
    let mut program = Program::new();
    program.push([
        li(SHADOW, SHADOW_PAGE << 12),
        oris(SHADOW, SHADOW, ESID_EA),
        li(27, 0),
    ]);
    // Classes 0 and 2 of a new Raw SPU on the console.
    let path = cellgov_micro_suite::required_capture!("spu_raw_lifecycle", "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    let console = payload.as_chunks::<4>().0;
    let [class_0, class_2] =
        [30, 77].map(|word: usize| u64::from(u32::from_be_bytes(console[word])));
    // The class of each call, then the shadow page's status before it, and
    // the status that it gives. Before the last call, the mailbox gets a
    // message and hypercall 66 clears the threshold bit.
    let rows = [(1, 0, 0), (0, 0, class_0), (2, 0, class_2), (2, 0, 0)];
    for (row, &(class, ..)) in rows.iter().enumerate() {
        if row == 3 {
            program.push([stw(27, PROBLEM, 0xC)]);
            program.push([mr(3, 26), li(4, 2), li(5, 0x10), li(6, 0)]);
            program.push(hypercall(CLEAR_SPE_INTERRUPT_STATUS));
        }
        program.send_load(None, ld(8, SHADOW, 0x140 + 8 * class));
        program.push([mr(3, 26), li(4, class)]);
        program.push(hypercall(GET_SPE_INTERRUPT_STATUS));
        program.push([mr(28, 4), mr(8, 3)]);
        program.push(send_r8());
        program.push([mr(8, 28)]);
        program.push(send_r8());
        program.send_load(None, ld(8, SHADOW, 0x140 + 8 * class));
    }
    let at = program.last(ld(8, SHADOW, 0x800));

    let run = program.run();
    let left = unsourced_stop(at, 0x800, GET_SPE_INTERRUPT_STATUS, "a copy of MFC_DSIPR");
    assert_eq!(run.stop, left);
    let words: Vec<u64> = run
        .console
        .as_chunks::<8>()
        .0
        .iter()
        .map(|word| u64::from_be_bytes(*word))
        .collect();
    let expected: Vec<u64> = rows
        .iter()
        .flat_map(|&(_, before, status)| [before, 0, status, status])
        .collect();
    assert_eq!(words, expected, "{words:x?}");
}

#[test]
fn an_access_that_the_model_does_not_answer_stops_before_it_lands() {
    use SpeAreaCause::{Refused, Unmodelled};
    use SpuAreaRefusal::ImplementationRegister;
    // The registers of an SPU's context that no source gives.
    // [OFW-4.93 lv2_kernel a:0x8000000000043C40-0x8000000000043C80]
    // [OFW-4.93 lv2_kernel a:0x8000000000044D20-0x8000000000044D2C]
    // [OFW-4.93 lv2_kernel a:0x8000000000044E34-0x8000000000044E58]
    let queues = Refused(ImplementationRegister("MFC_CSR_ImplRegs"));
    let controls = Refused(ImplementationRegister("MFC_Cntl1_ImplRegs"));
    let commands = Refused(ImplementationRegister("PV2_ImplRegs"));
    let select = |channel| [li(10, channel), std(10, CONTROL, INDEX)];
    let channel_store = |channel, half, value| {
        let [number, index] = select(channel);
        [number, index, li(10, value), std(10, CONTROL, half)]
    };
    // A message in SPU_In_Mbox.
    let message = [stw(27, PROBLEM, 0xC)];
    let unknown = Refused(SpuAreaRefusal::UnknownBits(u64::MAX));
    let cases = [
        (
            vec![],
            ld(10, LS, 0x200),
            0x200,
            Refused(SpuAreaRefusal::UnwrittenLocalStore),
        ),
        (
            vec![li(10, 0x1FF), std(10, CONTROL, STORAGE_LIMIT)],
            stw(10, LS, 0x200),
            0x200,
            Refused(SpuAreaRefusal::PastStorageLimit),
        ),
        // S of MFC_MSSync before the first request.
        (
            vec![],
            lwz(8, EXTRA, 0),
            0x4_0000,
            Refused(SpuAreaRefusal::UnknownBits(1)),
        ),
        (
            vec![li(10, 2)],
            stw(10, PROBLEM, 0x1C),
            0x4_401C,
            Refused(SpuAreaRefusal::RunRequest(2)),
        ),
        (
            vec![],
            lwz(10, PROBLEM, 0x24),
            0x4_4024,
            Refused(SpuAreaRefusal::UnknownBits(0xFFFF_FFFE)),
        ),
        (
            vec![],
            stw(27, PROBLEM, 0x24),
            0x4_4024,
            Refused(SpuAreaRefusal::ReadOnly),
        ),
        (vec![], ld(10, SLB, SLB_INDEX), 0x6_1108, unknown),
        // The SPU has the entries 0 to 7.
        (
            vec![li(10, 8)],
            std(10, SLB, SLB_INDEX),
            0x6_1108,
            Refused(SpuAreaRefusal::StoreBits(8)),
        ),
        // The word of a valid entry of segment 0 with the class 0 names
        // segment 0 and the class 1 in an invalidate.
        (
            vec![li(10, 0), oris(10, 10, SLB_V), std(10, SLB, SLB_ESID)],
            std(10, SLB, SLB_INVALIDATE_ENTRY),
            0x6_1120,
            Refused(SpuAreaRefusal::SlbClass),
        ),
        (vec![], ld(8, EXTRA, 0), 0x6_2000, queues),
        (vec![], std(8, EXTRA, 0x2F8), 0x6_22F8, queues),
        (
            vec![],
            lwz(10, MFC, 0),
            0x6_3000,
            Refused(SpuAreaRefusal::PartialRegister),
        ),
        (
            vec![],
            std(28, MFC, 0),
            0x6_3000,
            Refused(SpuAreaRefusal::StoreBits(0x2000)),
        ),
        (vec![], ld(8, EXTRA, 0x8), 0x6_3008, controls),
        // S and A of SPU_PrivCntl [CBEA p:234 s:16.1].
        (
            vec![],
            std(27, CONTROL, PRIV_CNTL),
            0x6_4040,
            Refused(SpuAreaRefusal::StoreBits(1)),
        ),
        (
            vec![li(10, 6)],
            std(10, CONTROL, PRIV_CNTL),
            0x6_4040,
            Refused(SpuAreaRefusal::StoreBits(2)),
        ),
        (
            vec![li(10, 0x1FE)],
            std(10, CONTROL, STORAGE_LIMIT),
            0x6_4058,
            Refused(SpuAreaRefusal::StorageLimitValue(0x1FE)),
        ),
        // The SPU branches to itself.
        (
            vec![
                lis(10, 0x3200),
                stw(10, LS, 0),
                stw(27, PROBLEM, 0x1C),
                li(10, 0x1FF),
            ],
            std(10, CONTROL, STORAGE_LIMIT),
            0x6_4058,
            Refused(SpuAreaRefusal::StorageLimitInUse),
        ),
        // The mask enables Mb. The message raises the count of the event
        // status unless Mb was pending before, and no store gave the
        // pending events.
        (
            [&channel_store(1, DATA, 0x10)[..], &message, &select(0)].concat(),
            ld(10, CONTROL, COUNT),
            0x6_4068,
            unknown,
        ),
        // The message raises an enabled Mb that a store left pending.
        (
            [
                &channel_store(1, DATA, 0x10)[..],
                &channel_store(0, DATA, 0x10),
                &message,
            ]
            .concat(),
            ld(10, CONTROL, COUNT),
            0x6_4068,
            unknown,
        ),
        // The count 0 removes the message whose word the data port gave.
        (
            [
                &channel_store(29, DATA, 0)[..],
                &message,
                &channel_store(29, COUNT, 0),
            ]
            .concat(),
            ld(10, CONTROL, DATA),
            0x6_4070,
            unknown,
        ),
        // The second load reaches the entry after the oldest message.
        (
            [
                &channel_store(29, DATA, 0)[..],
                &message,
                &select(29),
                &[ld(10, CONTROL, DATA)],
            ]
            .concat(),
            ld(10, CONTROL, DATA),
            0x6_4070,
            unknown,
        ),
        // A reserved doubleword.
        (vec![], std(27, CONTROL, 0x80), 0x6_4080, Unmodelled),
        (vec![], std(8, EXTRA, 0x8), 0x6_5008, commands),
        (vec![], ld(8, EXTRA, 0x20), 0x6_5020, commands),
    ];
    for (setup, access, offset, cause) in cases {
        let mut program = Program::new();
        // An access whose base register is EXTRA reaches a page of its own.
        if (access >> 16) & 0x1F == EXTRA {
            program.map_extra(offset as u32 & !0xFFF);
        }
        program.push([li(27, 1), li(28, 0x2001)]);
        program.push(setup);
        let at = program.last(access);
        let ea = match cause {
            Unmodelled => Some(u64::from((ESID_EA << 16) | (4 << 12) | 0x80)),
            Refused(ImplementationRegister(_)) => {
                Some(u64::from((ESID_EA << 16) | (EXTRA_PAGE << 12)) | (offset & 0xFFF))
            }
            _ => None,
        };
        let expected = stop(cause, at, offset, ea);
        assert_eq!(program.run().stop, expected, "{offset:#x} {access:#010x}");
    }
}

#[test]
fn an_spu_that_lv1_took_back_answers_no_later_spe() {
    let mut program = Program::new();
    program.push([stw(10, LS, 0)]);
    // mfmsr r24; xori r24, r24, MSR_DR; mtmsrd r24; isync
    program.push([
        0x7C00_00A6 | (24 << 21),
        0x6800_0000 | (24 << 21) | (24 << 16) | MSR_DR as u32,
        0x7C00_0164 | (24 << 21),
        0x4C00_012C,
    ]);
    for n in 1..=SHADOW_PAGE {
        program.push([li(5, 0), li(6, 0)]);
        program.write_entry(n);
    }
    // The second SPE is there before the first goes, because no construct
    // after a destruct gets an answer.
    program.construct();
    program.push([mr(27, 6), mr(30, 8), mr(28, 9), mr(3, 26)]);
    program.push(hypercall(DESTRUCT_LOGICAL_SPE));
    program.push([mr(6, 27), mr(8, 30), mr(9, 28)]);
    program.enable_and_map();
    program.push([
        ori(9, 24, MSR_DR as u32),
        0x7C00_0164 | (9 << 21),
        0x4C00_012C,
    ]);
    let at = program.last(lwz(10, LS, 0));
    let expected = stop(SpeAreaCause::Refused(SpuAreaRefusal::Released), at, 0, None);
    assert_eq!(program.run().stop, expected);
}
