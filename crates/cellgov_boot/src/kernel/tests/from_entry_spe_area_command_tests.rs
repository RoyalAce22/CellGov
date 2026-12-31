//! The MFC commands that an SPU program issues itself, after a supervisor
//! program started it in the area of an enabled SPE.

use cellgov_core::{RefusedSpuMfc, SpuMfcStop};
use cellgov_exec::{MfcAccess, MfcRefusal, MfcTranslationError, RefusedMfcCommand};
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::hw::spu::*;

use super::proxy::{console_words, WRITTEN_PAGE};
use super::run::{spu_il, spu_rdch, spu_stqa, spu_wrch, SPU_STOP, START};
use super::translation::KEYED_PAGE;
use super::*;

#[path = "from_entry_spe_area_ea_bound_console_tests.rs"]
mod ea_bound_console;

const SEGMENT: u32 = ESID_EA << 16;

/// The page of main storage that the commands name, with the entry of
/// [`KEYED_PAGE`], and its first doubleword.
const SOURCE: u32 = SEGMENT | (KEYED_PAGE << 12);
const FIRST: u32 = 0x1234;

/// The local store addresses of the line and of the MFC list.
const LINE: u32 = 0x400;
const LIST: u32 = 0x800;

/// `ilhu rt, high; iohl rt, low` [SPU-ISA p:51 s:4] [SPU-ISA p:54 s:4].
fn spu_word(rt: u32, value: u32) -> [u32; 2] {
    [
        0x082 << 23 | (value >> 16) << 7 | rt,
        0x0C1 << 23 | (value & 0xFFFF) << 7 | rt,
    ]
}

/// `lqa rt, at` [SPU-ISA p:34 s:3].
fn spu_lqa(rt: u32, at: u32) -> u32 {
    0x061 << 23 | (at >> 2) << 7 | rt
}

/// `ai rt, ra, 1` [SPU-ISA p:61 s:5].
fn spu_increment(rt: u32, ra: u32) -> u32 {
    0x1C << 24 | 1 << 14 | ra << 7 | rt
}

/// The writes of a command's parameters and of its word.
fn command(word: u32, lsa: u32, ea: u32, size: u32, tag: u32) -> Vec<u32> {
    let parameters = [
        (MFC_LSA, lsa),
        (MFC_EAL, ea),
        (MFC_SIZE, size),
        (MFC_TAG_ID, tag),
        (MFC_CMD, word),
    ];
    let writes = parameters.map(|(channel, value)| {
        let [high, low] = spu_word(3, value);
        [high, low, spu_wrch(channel, 3)]
    });
    writes.concat()
}

/// Stores the list elements `(size, address)` at [`LIST`].
fn list(elements: [(u32, u32); 2]) -> Vec<u32> {
    let mut code = Vec::new();
    // `cwd r5, at(r6)` with r6 = 0 [SPU-ISA p:44 s:3], and
    // `shufb r7, r4, r7, r5` [SPU-ISA p:116 s:5].
    let words = elements.into_iter().flat_map(|(size, ea)| [size, ea]);
    code.push(spu_il(6, 0));
    code.push(spu_il(7, 0));
    for (at, word) in (0..).step_by(4).zip(words) {
        code.extend(spu_word(4, word));
        code.push(0x1F6 << 21 | at << 14 | 6 << 7 | 5);
        code.push(0xB << 28 | 7 << 21 | 7 << 14 | 4 << 7 | 5);
    }
    code.push(spu_stqa(7, LIST));
    code
}

/// Waits until no command of the tag group 0 is in the queue.
fn wait() -> [u32; 5] {
    [
        spu_il(4, 1),
        spu_wrch(MFC_WR_TAG_MASK, 4),
        spu_il(4, MFC_TAG_UPDATE_ALL),
        spu_wrch(MFC_WR_TAG_UPDATE, 4),
        spu_rdch(4, MFC_RD_TAG_STAT),
    ]
}

/// The command `word` for the whole line at [`SOURCE`]. The `list` forms
/// name the list at [`LIST`].
fn whole_line(word: u32) -> Vec<u32> {
    match word {
        MFC_GETL | MFC_PUTL => command(word, LINE, LIST, 16, 0),
        _ => command(word, LINE, SOURCE, 128, 0),
    }
}

/// The store of the list whose two elements name the line at [`SOURCE`].
fn line_list() -> Vec<u32> {
    list([(64, SOURCE), (64, SOURCE + 64)])
}

/// An SPU program that gets the line at [`SOURCE`] with the command
/// `load` and puts it back with `store`. Between the two, it adds 1 to each
/// word of the first quadword.
fn round_trip(load: u32, store: u32) -> Vec<u32> {
    let mut code = line_list();
    code.extend(whole_line(load));
    code.extend(wait());
    code.extend([spu_lqa(5, LINE), spu_increment(5, 5), spu_stqa(5, LINE)]);
    code.extend(whole_line(store));
    code.extend(wait());
    code.push(SPU_STOP);
    code
}

/// A program whose SPU runs `code` with a page of the kernel behind
/// [`SOURCE`]. It sends one word to the console first.
fn with_spu(setup: &[u32], code: &[u32]) -> Program {
    let mut program = Program::with_source();
    program.push(setup.iter().copied());
    program.start_spu(code);
    program
}

/// A program that runs `code` to its stop. It then sends the first two
/// doublewords of the page and those of the line in the local store.
pub(super) fn sends_the_line_after(code: &[u32]) -> Program {
    let mut program = with_spu(&[], code);
    program.wait_for_stop();
    for offset in [0, 8] {
        program.push([lis(9, 1), ori(9, 9, WRITTEN_PAGE << 12 & 0xFFFF)]);
        program.push([oris(9, 9, ESID_EA)]);
        program.send_load(None, ld(8, 9, offset));
    }
    program.send_load(None, ld(8, LS, LINE));
    program.send_load(None, ld(8, LS, LINE + 8));
    program.push(hypercall(STOP_CALL));
    program
}

/// The program of the get and the put.
pub(super) fn gets_and_puts() -> Program {
    sends_the_line_after(&round_trip(MFC_GET, MFC_PUT))
}

#[test]
fn an_spu_changes_a_line_of_the_kernel_and_the_page_table_entry_holds_r_and_c() {
    let rows = [
        (MFC_GET, MFC_PUT),
        (MFC_GET, MFC_SDCRZ),
        (MFC_GETF, MFC_PUTF),
        (MFC_GETL, MFC_PUTL),
        (MFC_GETLLAR, MFC_PUTLLC),
        (MFC_GETLLAR, MFC_PUTLLUC),
        (MFC_GETLLAR, MFC_PUTQLLUC),
    ];
    for (load, store) in rows {
        let rt = sends_the_line_after(&round_trip(load, store)).stopped_runtime();
        let words = console_words(&rt);
        let first = 1 << 32 | u64::from(FIRST + 1);
        let second = 1 << 32 | 1;
        // [CBEA p:64 s:7.7.3] sdcrz sets each byte of the data block to 0.
        let main = match store {
            MFC_SDCRZ => [0, 0],
            _ => [first, second],
        };
        // The first word is the SLB entry before the program's store.
        let expected = [0, main[0], main[1], first, second];
        assert_eq!(words, expected, "{load:#x} {store:#x}: {words:x?}");

        // Only the MFC reaches the entry, so its commands set R and C.
        let put = MfcAccess::Put;
        let page = rt.translate_spu_mfc_address(u64::from(SPU), u64::from(SOURCE), put);
        assert_eq!(page.unwrap().entry_writes, [], "{load:#x} {store:#x}");
    }
}

#[test]
fn a_command_that_reads_the_kernels_line_shows_it_in_the_window_and_leaves_c() {
    for load in [MFC_GET, MFC_GETL, MFC_GETLLAR] {
        // No store of the SPU writes the line, so the window gets it from
        // the command.
        let mut code = line_list();
        code.extend(whole_line(load));
        code.extend(wait());
        code.push(SPU_STOP);
        let rt = sends_the_line_after(&code).stopped_runtime();
        let words = console_words(&rt);
        let first = u64::from(FIRST);
        assert_eq!(words, [0, first, 0, first, 0], "{load:#x}: {words:x?}");

        // [PPC-Book3 p:44 s:4.9] Figure 29: a load sets R and not C.
        let left = [MfcAccess::Get, MfcAccess::Put].map(|access| {
            let page = rt.translate_spu_mfc_address(u64::from(SPU), u64::from(SOURCE), access);
            page.unwrap().entry_writes.len()
        });
        assert_eq!(left, [0, 1], "{load:#x}: the bits that each access sets");
    }
}

#[test]
fn a_put_waits_for_the_bytes_of_a_get_ahead_of_it() {
    // Nothing else writes the line that the put reads. A put of one line is
    // one bus request, which the model completes after the earlier get, so
    // the put needs no fence here. A longer put needs one.
    for (put, size) in [(MFC_PUTF, 128), (MFC_PUT, 128), (MFC_PUTF, 256)] {
        let mut code = command(MFC_GET, LINE, SOURCE, size, 0);
        code.extend(command(put, LINE, SOURCE + 0x200, size, 0));
        code.extend(wait());
        code.push(SPU_STOP);
        let rt = sends_the_line_after(&code).stopped_runtime();
        let copy = ByteRange::new(GuestAddr::new(0x3_0200), 8).unwrap();
        let copy = rt.memory().read(copy).unwrap();
        assert_eq!(copy[..], u64::from(FIRST).to_be_bytes(), "{put:#x} {size}");
    }
}

/// The word of `MFC_CNTL` that the window shows, and whether the queue
/// holds a command or the SPU holds a list.
fn queue_state(rt: &Runtime) -> (u64, bool, bool) {
    let window = ByteRange::new(GuestAddr::new(AREA + 0x6_3000), 8).unwrap();
    let word = rt.memory().read(window).unwrap();
    let units = (0..16).map(cellgov_event::UnitId::new);
    let list = units
        .filter_map(|id| rt.registry().get(id))
        .any(|unit| unit.holds_list());
    let word = u64::from_be_bytes(word[..].try_into().unwrap());
    (word, !rt.dma_queue().is_empty(), list)
}

/// The kernel's store of the count 0 of `MFC_RdListStallStat`. lv1's reset
/// gives no such count, and the SPU's access to the channel depends on it.
fn stall_count_0() -> [u32; 4] {
    [
        li(10, MFC_RD_LIST_STALL_STAT.into()),
        std(10, CONTROL, INDEX),
        li(10, 0),
        std(10, CONTROL, COUNT),
    ]
}

/// A program whose SPU acknowledges a stalled list, waits for the list and
/// stops. The SPU does not read the stall status.
pub(super) fn acknowledges_an_unread_stall() -> Program {
    let mut code = list([(MFC_LIST_STALL_NOTIFY | 64, SOURCE), (64, SOURCE + 64)]);
    code.extend(command(MFC_GETL, LINE, LIST, 16, 0));
    code.extend([
        // `rchcnt r4, channel` [SPU-ISA p:249 s:11], and `brz r4` back to
        // it [SPU-ISA p:183 s:7].
        0x00F << 21 | u32::from(MFC_RD_LIST_STALL_STAT) << 7 | 4,
        0x040 << 23 | 0xFFFF << 7 | 4,
        spu_il(4, 0),
        spu_wrch(MFC_WR_LIST_STALL_ACK, 4),
    ]);
    code.extend(wait());
    code.push(SPU_STOP);
    let mut program = with_spu(&stall_count_0(), &code);
    program.wait_for_stop();
    program
}

#[test]
fn mfc_cntl_shows_a_queue_that_holds_a_command_or_a_stalled_list() {
    // The list stalls after its first element, and an acknowledgment of tag
    // group 0 starts it again.
    let mut code = list([(MFC_LIST_STALL_NOTIFY | 64, SOURCE), (64, SOURCE + 64)]);
    code.extend(command(MFC_GETL, LINE, LIST, 16, 0));
    code.extend([
        spu_rdch(4, MFC_RD_LIST_STALL_STAT),
        spu_il(4, 0),
        spu_wrch(MFC_WR_LIST_STALL_ACK, 4),
    ]);
    code.extend(wait());
    code.push(SPU_STOP);
    let mut program = with_spu(&stall_count_0(), &code);
    program.wait_for_stop();
    program.push(hypercall(STOP_CALL));

    /// Q of `MFC_CNTL` [CBEA p:229 s:15.10].
    const Q: u64 = 1 << 14;
    let (mut rt, _) = program.start();
    let mut seen = std::collections::BTreeSet::new();
    let mut spu_step_end = rt.time();
    // The bound is the step cap of `start`.
    for _ in 0..=10_000 {
        let Ok(mut step) = rt.step() else { break };
        assert_eq!(step.result.fault, None);
        rt.commit_step(&mut step).unwrap();
        // The area shows a step of the SPU when no runnable clock is before
        // the end of the step. Units 0 and 1 run the threads of the PPE.
        if step.unit.raw() > 1 {
            spu_step_end = rt.time();
        }
        let units = rt.registry();
        if units
            .runnable_ids()
            .any(|id| units.clock(id) < spu_step_end)
        {
            continue;
        }
        let (word, queued, list) = queue_state(&rt);
        assert_eq!(word & Q == 0, queued || list, "{word:#x} {queued} {list}");
        seen.insert((queued, list));
    }
    let refusal = rt.hypervisor().refusal();
    assert!(
        matches!(refusal, Some(HypercallRefusal::Unmodelled { number, .. })
            if number == STOP_CALL),
        "the program did not reach its end: {refusal:x?}"
    );
    let states = [(false, false), (false, true), (true, false), (true, true)];
    assert_eq!(seen, std::collections::BTreeSet::from(states));
}

/// The stop of a run at a command of the SPU. `pc` is the local store
/// address of the command's last write.
fn refused(pc: u64, word: u32, ea: impl Into<u64>, refusal: MfcRefusal) -> KernelRunStop {
    let command = RefusedMfcCommand {
        word,
        ea: ea.into(),
        refusal,
    };
    KernelRunStop::SpuMfc(RefusedSpuMfc {
        spu: u64::from(SPU),
        stop: SpuMfcStop::Command { pc, command },
    })
}

#[test]
fn a_command_that_cellgov_does_not_run_stops_the_run_by_its_own_name() {
    use MfcRefusal::{Translation, Unmodelled, UnwrittenLocalStore};
    use MfcTranslationError::{NotFound, Protection, Segment};
    let get = |ea| command(MFC_GET, LINE, ea, 128, 0);
    let on = |word, ea| command(word, LINE, ea, 128, 0);
    let after = |first: Vec<u32>, last: Vec<u32>| [first, last].concat();
    let ea64 = u64::from;
    let hole = SEGMENT | (KEYED_PAGE + 3) << 12;
    let shadow = SEGMENT | SHADOW_PAGE << 12;
    let area = "its main storage is in the area of an SPU";
    let crosses = "its main storage crosses a page";
    let cache = "no source says which translation faults a cache store or flush raises";
    let end = "it runs past the end of the local store";
    let ahead = "it can read the local store before a queued get writes it";
    let waits = "the list waits for an earlier command, and the model translates no address \
                 after the issue";
    let elements = || list([(16, SOURCE), (16, 0x5000_0000)]);
    let unwritten = UnwrittenLocalStore;
    let held = "MFC_CNTL holds the queue suspended or purged";
    // Each row holds the case and the word that the kernel stores in
    // `MFC_CNTL` before the SPU starts. Then it holds the program of the SPU,
    // whose last word writes MFC_Cmd. Last come the command word, the
    // effective address and the refusal.
    let rows = [
        (
            "get, across a page",
            None,
            command(MFC_GET, LINE, SOURCE + 0xFF0, 32, 0),
            MFC_GET,
            SOURCE + 0xFF0,
            Unmodelled(crosses),
        ),
        // The program's own page of the SPU's local store.
        (
            "get, from the area of an SPU",
            None,
            get(SEGMENT | 1 << 12),
            MFC_GET,
            SEGMENT | 1 << 12,
            Unmodelled(area),
        ),
        (
            "get, no page table entry",
            None,
            get(hole),
            MFC_GET,
            hole,
            Translation(NotFound { ea: ea64(hole) }),
        ),
        (
            "get, no segment",
            None,
            get(0x5000_0000),
            MFC_GET,
            0x5000_0000,
            Translation(Segment { ea: 0x5000_0000 }),
        ),
        (
            "get, past the end of the local store",
            None,
            command(MFC_GET, 0x3_FFF0, SOURCE, 32, 0),
            MFC_GET,
            SOURCE,
            Unmodelled(end),
        ),
        // Pc of `MFC_CNTL`.
        (
            "get, purged queue",
            Some(0x8000),
            get(SOURCE),
            MFC_GET,
            SOURCE,
            Unmodelled(held),
        ),
        // Sc of `MFC_CNTL`.
        (
            "get, suspended queue",
            Some(1),
            get(SOURCE),
            MFC_GET,
            SOURCE,
            Unmodelled(held),
        ),
        (
            "getl, second element with no segment",
            None,
            after(elements(), command(MFC_GETL, LINE, LIST, 16, 0)),
            MFC_GETL,
            0x5000_0000,
            Translation(Segment { ea: 0x5000_0000 }),
        ),
        // Nothing wrote the list, whose words the model reads as 0.
        (
            "getl, unwritten list",
            None,
            command(MFC_GETL, LINE, LIST, 8, 0),
            MFC_GETL,
            0,
            unwritten(LIST),
        ),
        // The fence orders the list after the get.
        (
            "getlf, waits behind a get",
            None,
            after(get(SOURCE), command(MFC_GETLF, LINE, LIST, 8, 0)),
            MFC_GETLF,
            0,
            Unmodelled(waits),
        ),
        // No fence of its tag group holds the put behind the get.
        (
            "put, ahead of a queued get",
            None,
            after(
                command(MFC_GET, LINE, SOURCE, 256, 0),
                command(MFC_PUT, LINE, SOURCE + 0x200, 256, 0),
            ),
            MFC_PUT,
            SOURCE + 0x200,
            Unmodelled(ahead),
        ),
        (
            "put, unwritten line",
            None,
            on(MFC_PUT, SOURCE),
            MFC_PUT,
            SOURCE,
            unwritten(LINE),
        ),
        (
            "putf, ahead of a queued get of another tag",
            None,
            after(
                command(MFC_GET, LINE, SOURCE, 256, 0),
                command(MFC_PUTF, LINE, SOURCE + 0x200, 256, 1),
            ),
            MFC_PUTF,
            SOURCE + 0x200,
            Unmodelled(ahead),
        ),
        // An atomic command names its line.
        (
            "putlluc, read only page",
            None,
            on(MFC_PUTLLUC, shadow + 0x84),
            MFC_PUTLLUC,
            shadow + 0x80,
            Translation(Protection {
                ea: ea64(shadow) + 0x80,
            }),
        ),
        (
            "putlluc, unwritten line",
            None,
            on(MFC_PUTLLUC, SOURCE),
            MFC_PUTLLUC,
            SOURCE,
            unwritten(LINE),
        ),
        (
            "putqlluc, unwritten line",
            None,
            on(MFC_PUTQLLUC, SOURCE),
            MFC_PUTQLLUC,
            SOURCE,
            unwritten(LINE),
        ),
        (
            "sdcrf, unsourced fault",
            None,
            on(MFC_SDCRF, SOURCE),
            MFC_SDCRF,
            SOURCE,
            Unmodelled(cache),
        ),
        (
            "sdcrst, unsourced fault",
            None,
            on(MFC_SDCRST, SOURCE),
            MFC_SDCRST,
            SOURCE,
            Unmodelled(cache),
        ),
    ];
    for (case, control, code, word, ea, refusal) in rows {
        let store = control.map(|value| [li(10, 0), ori(10, 10, value), std(10, MFC, 0)]);
        let mut program = with_spu(store.as_ref().map_or(&[][..], |words| words), &code);
        program.wait_for_stop();
        let pc = u64::from(START) + 4 * (code.len() as u64 - 1);
        let expected = refused(pc, word, ea, refusal);
        assert_eq!(program.run().stop, expected, "{case}: {refusal}");
    }
}

#[test]
fn a_take_back_of_an_spu_whose_queue_holds_a_command_stops_by_name() {
    // The kernel writes a flag that the SPU changes after its commands, so
    // the destruct finds them in the queue.
    let flag = LINE + 0x20;
    let mut code = Vec::new();
    for _ in 0..8 {
        code.extend(command(MFC_GET, 0x1000, SOURCE, 0x1000, 0));
    }
    code.extend([spu_il(5, 1), spu_stqa(5, flag)]);
    code.extend(wait());
    code.push(SPU_STOP);
    let mut program = with_spu(&[li(10, 0), stw(10, LS, flag)], &code);
    let again = program.next();
    // cmpwi r8, 1; bne again
    program.push([lwz(8, LS, flag), 0x2C08_0001]);
    let back = again.wrapping_sub(program.next()) as u32 & 0xFFFC;
    program.push([0x4082_0000 | back, mr(3, 26)]);
    program.push(hypercall(DESTRUCT_LOGICAL_SPE));
    let expected = KernelRunStop::SpuMfc(RefusedSpuMfc {
        spu: u64::from(SPU),
        stop: SpuMfcStop::TakenBack,
    });
    assert_eq!(program.run().stop, expected);
}
