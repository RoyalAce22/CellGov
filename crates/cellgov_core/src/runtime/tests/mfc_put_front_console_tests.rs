//! Puts whose read-only page starts inside a line of the put, as the
//! `spu_mfc_put_partial_rodata` capture shows them.
//!
//! The console lands each byte in front of the read-only page, also when
//! the page boundary falls inside a 128-byte line, and raises the
//! data-storage cause with MFC_DAR at the first byte of the page.
//!
//! The front lands as a completed put lands: in queue order among the
//! drain's completions, and only when the register files settle it.

use cellgov_dma::{DmaCompletion, DmaDirection, DmaRequest, MfcCommandError, TransferReach};
use cellgov_event::UnitId;
use cellgov_lv2::ThreadGroupTable;
use cellgov_mem::{
    ByteRange, DmaView, GuestAddr, GuestMemory, OwnedBytes, PageSize, Region, RegisterStore,
    RegisterWord,
};
use cellgov_ps3_abi::lv2::spu::event;
use cellgov_time::{Budget, GuestTicks};

use super::mfc_exception_console_tests::{records, run_watching, Issue, EXIT_DONE, FILL};
use crate::runtime::spaces::SpaceTable;
use crate::runtime::state::Runtime;

/// The words the probe fills the 128 bytes below the read-only page with
/// start at this value and count up.
const BELOW_FILL: u32 = 0x7A11_0000;

#[test]
fn a_put_whose_read_only_page_starts_inside_a_line_lands_each_byte_in_front_of_the_page_as_on_the_console(
) {
    let (page, cases) = records("spu_mfc_put_partial_rodata", 4, 96, 6);
    let regions = || {
        vec![
            Region::new(0, 0x1_0000, "data", PageSize::Page64K),
            Region::new(page - 0x1_0000, 0x1_0000, "read-write", PageSize::Page64K),
            Region::new(page, 0x1_0000, "main", PageSize::Page64K),
        ]
    };
    let seeded: Vec<(u64, u32)> = (0..32u32)
        .map(|i| (page - 128 + 4 * u64::from(i), BELOW_FILL + i))
        .collect();
    // The words the probe reads afterwards, in the record's order after
    // the put's size.
    let watch = [
        page - 128,
        page - 68,
        page - 64,
        page - 20,
        page - 16,
        page - 4,
    ];
    // (case, bytes below the page where the put starts, the put's size,
    // whether the console refused it). Sorted by case.
    let rows = [
        (0, 64, 128, true),
        (1, 16, 32, true),
        (2, 64, 256, true),
        (3, 128, 128, false),
    ];
    assert_eq!(rows.len(), cases.len());
    for (k, below, size, refused) in rows {
        let console = &cases[k];
        assert_eq!(console.target, page - below, "case {k}");
        assert_eq!(console.after[1], size as u32, "case {k}: the put's size");
        let console_words: Vec<u32> = std::iter::once(console.after[0])
            .chain(console.after[2..].iter().copied())
            .collect();
        // Each watched word in front of the put keeps the probe's fill,
        // and each one the put covers holds the put's data.
        let landed: Vec<u32> = watch
            .iter()
            .map(|&at| {
                if at >= page - below {
                    FILL
                } else {
                    BELOW_FILL + ((at - (page - 128)) / 4) as u32
                }
            })
            .collect();
        assert_eq!(console_words, landed, "case {k}: the console's words");
        if refused {
            assert_eq!(console.received, 0, "case {k}: the event came");
            assert_eq!(console.cause, event::EXCEPTION_MFC_STORAGE, "case {k}");
            assert_eq!(console.dar, page, "case {k}: MFC_DAR");
            assert_eq!(console.marker, 0, "case {k}: the SPU stopped at the put");
        } else {
            assert_ne!(console.received, 0, "case {k}: no event");
            assert_eq!(console.marker, EXIT_DONE, "case {k}: the put completed");
        }

        let (events, kept, words) = run_watching(
            regions(),
            Issue::new(DmaDirection::Put, page - below).of(size),
            page + 0x100,
            false,
            &seeded,
            &[],
            &watch,
        );
        let causes: Vec<(u64, u64)> = events
            .iter()
            .map(|&(_, data2, data3)| (data2 & 0xFFFF_FFFF, data3))
            .collect();
        let want: Vec<(u64, u64)> = refused
            .then_some((u64::from(console.cause), console.dar))
            .into_iter()
            .collect();
        assert_eq!(causes, want, "case {k}: the event");
        assert!(!kept, "case {k}: no exception is kept for the host");
        assert_eq!(
            words,
            console_words.iter().map(|&w| Some(w)).collect::<Vec<_>>(),
            "case {k}: the words around the page boundary"
        );
    }
}

/// The first byte of the protected read-only page in [`front_memory`].
const PAGE: u64 = 0x1_0000;

/// The unmodelled span that holds the owning device's register word.
const REGISTERS: (u64, u64) = (0x240_0381_0000, 0x1_0000);

/// The register word whose value names the device's 8 owned bytes.
const REGISTER: u64 = REGISTERS.0 + 0x10;

/// The unit that issues each put.
const ISSUER: UnitId = UnitId::new(0);

fn refuse(_: &mut [RegisterWord], _: usize, _: RegisterStore, _: DmaView<'_>) -> bool {
    false
}

fn at_word(words: &[RegisterWord]) -> OwnedBytes {
    ByteRange::new(GuestAddr::new(u64::from(words[0].value)), 8)
        .map_or(OwnedBytes::Unnamed, OwnedBytes::Range)
}

/// Two 64 KiB pages, the second read-only and protected. With `owned`,
/// a device owns the 8 bytes from `owned` on. With `unmapped`, the MFC
/// does not translate that span, given as start and length.
fn front_memory(owned: Option<u64>, unmapped: Option<(u64, u64)>) -> GuestMemory {
    let regions = vec![Region::new(0, 2 * PAGE as usize, "main", PageSize::Page64K)];
    let mut mem = GuestMemory::from_regions(regions).expect("one region");
    if let Some((base, len)) = unmapped {
        mem.declare_mfc_unmapped(base, len);
    }
    if let Some(owned) = owned {
        mem.declare_unmodelled(REGISTERS.0, REGISTERS.1)
            .expect("a span");
        mem.declare_registers(&[(REGISTER, RegisterWord::known(owned as u32))], refuse)
            .expect("a word of the span");
        mem.declare_register_owner(REGISTER, at_word)
            .expect("the word is declared");
    }
    mem.declare_read_only(PAGE, PAGE);
    mem.protect_read_only();
    mem
}

/// A put of `len` bytes from local store 0 to main storage at `ea`.
fn put(ea: u64, len: u64) -> DmaCompletion {
    let local = ByteRange::new(GuestAddr::new(0), len).expect("range");
    let main = ByteRange::new(GuestAddr::new(ea), len).expect("range");
    let request = DmaRequest::new(DmaDirection::Put, local, main, ISSUER).expect("equal lengths");
    DmaCompletion::new(request, GuestTicks::ZERO)
}

/// A put that the read-only page refuses as a data-storage fault lands
/// its front, unless the front holds a byte a device owns, which holds
/// the put as a completed put over that byte is. A device byte past the
/// front changes nothing. A put that an MFC-unmapped span refuses as a
/// data-segment fault first lands no front.
#[test]
fn a_refused_put_lands_its_front_only_as_a_data_storage_fault_and_holds_it_when_a_register_file_cannot_settle_it(
) {
    let front = TransferReach::RefuseAfterFront {
        error: MfcCommandError::DataStorage { ea: PAGE - 64 },
        front: 64,
    };
    let segment = TransferReach::Refuse(MfcCommandError::DataSegment { ea: PAGE - 64 });
    // (the device's owned bytes, the MFC-unmapped span, what the queue
    // does with the put). Sorted by the owned bytes, then the span.
    let rows = [
        (None, None, front),
        (None, Some((PAGE - 32, 16)), segment),
        (Some(PAGE - 32), None, TransferReach::Hold),
        (Some(PAGE + 32), None, front),
    ];
    let (spaces, groups) = (SpaceTable::default(), ThreadGroupTable::new());
    let c = put(PAGE - 64, 128);
    for (owned, unmapped, want) in rows {
        let memory = front_memory(owned, unmapped);
        let reached = crate::runtime::dma::probe_reach(&memory, &spaces, &groups, &c, true);
        assert_eq!(reached, want, "owned {owned:x?}, unmapped {unmapped:x?}");
    }
}

/// A drain of the runtime's DMA queue.
type Drain = fn(&mut Runtime);

/// A put that the read-only page refuses lands its front after a put
/// queued before it over the same bytes, on both drains.
#[test]
fn a_refused_put_lands_its_front_after_the_completions_queued_before_it() {
    // (the drain, by name). Sorted by name.
    let drains: [(&str, Drain); 2] = [
        ("at step entry", |rt| {
            rt.fire_dma_completions();
        }),
        ("at the end of the scenario", Runtime::drain_pending_dma),
    ];
    for (name, drain) in drains {
        let mut rt = Runtime::new(front_memory(None, None), Budget::new(100), 100);
        rt.dma_queue
            .enqueue(put(PAGE - 64, 16), Some(vec![0x11; 16]));
        rt.dma_queue
            .enqueue(put(PAGE - 64, 128), Some(vec![0x22; 128]));
        drain(&mut rt);
        let below = ByteRange::new(GuestAddr::new(PAGE - 64), 64).expect("range");
        let page = ByteRange::new(GuestAddr::new(PAGE), 64).expect("range");
        assert_eq!(
            rt.memory().read(below).expect("mapped").to_vec(),
            [0x22; 64],
            "{name}: the later put's front"
        );
        assert_eq!(
            rt.memory().read(page).expect("mapped").to_vec(),
            [0; 64],
            "{name}: the read-only page"
        );
        assert!(rt.take_mfc_exception().is_some(), "{name}: the refusal");
    }
}

/// The console lands each byte in front of a page that nothing maps when
/// a put runs into it, as it does in front of a read-only page, and
/// raises the data-storage cause with MFC_DAR at the first byte of the
/// page, as the `spu_mfc_put_crosses_unmapped` capture shows. CellGov's
/// MFC refuses the put with the same cause and MFC_DAR, but it lands no
/// byte in front of the page.
#[test]
fn a_put_that_runs_into_an_unmapped_page_differs_from_the_console_in_its_event_and_its_front() {
    let (line, cases) = records("spu_mfc_put_crosses_unmapped", 3, 96, 4);
    let regions = || {
        vec![
            Region::new(0, 0x1_0000, "data", PageSize::Page64K),
            Region::new(line & !0xFFFF, 0x1_0000, "main", PageSize::Page64K),
        ]
    };
    let seeded: Vec<(u64, u32)> = (0..32u32)
        .map(|i| (line + 4 * u64::from(i), BELOW_FILL + i))
        .collect();
    let watch = [line, line + 60, line + 64, line + 124];
    // (case, bytes above the line where the put starts, the put's size,
    // whether the console refused it). Sorted by case.
    let rows = [(0, 0, 128, false), (1, 0, 256, true), (2, 64, 128, true)];
    assert_eq!(rows.len(), cases.len());
    for (k, above, size, refused) in rows {
        let console = &cases[k];
        assert_eq!(console.target, line + above, "case {k}");
        assert_eq!(console.after[1], size as u32, "case {k}: the put's size");
        let console_words: Vec<u32> = std::iter::once(console.after[0])
            .chain(console.after[2..].iter().copied())
            .collect();
        if refused {
            assert_eq!(console.received, 0, "case {k}: the event came");
            assert_eq!(console.cause, event::EXCEPTION_MFC_STORAGE, "case {k}");
            assert_eq!(console.dar, line + 128, "case {k}: MFC_DAR");
            assert_eq!(console.marker, 0, "case {k}: the SPU stopped at the put");
        } else {
            assert_ne!(console.received, 0, "case {k}: no event");
            assert_eq!(console.marker, EXIT_DONE, "case {k}: the put completed");
        }
        // The words a put leaves: each one the put covers in front of the
        // page holds the put's data.
        let landed: Vec<u32> = watch
            .iter()
            .enumerate()
            .map(|(i, &at)| {
                if at >= line + above {
                    FILL
                } else {
                    BELOW_FILL + [0, 15, 16, 31][i]
                }
            })
            .collect();
        assert_eq!(console_words, landed, "case {k}: the console's words");

        let (events, kept, words) = run_watching(
            regions(),
            Issue::new(DmaDirection::Put, line + above).of(size),
            0x100,
            false,
            &seeded,
            &[],
            &watch,
        );
        let causes: Vec<(u64, u64)> = events
            .iter()
            .map(|&(_, data2, data3)| (data2 & 0xFFFF_FFFF, data3))
            .collect();
        let memory = GuestMemory::from_regions(regions()).expect("disjoint regions");
        let refusal = cellgov_dma::translation_fault(&memory, &put(line + above, size), true);
        if refused {
            assert_eq!(
                refusal,
                Some(MfcCommandError::DataStorage { ea: console.dar }),
                "case {k}: the MFC's refusal and MFC_DAR"
            );
            // The kernel's answer to a data-storage refusal at an unbacked
            // page is not modelled, so the runtime keeps it for the host.
            assert_eq!(
                (causes, kept, words),
                (vec![], true, seeded_words(&watch, &seeded)),
                "case {k}: the known defect changed: assert the console's \
                 storage event at the page and the front's bytes"
            );
        } else {
            assert_eq!(refusal, None, "case {k}: the MFC's refusal");
            assert!(!kept, "case {k}: no exception is kept for the host");
            assert_eq!(causes, vec![], "case {k}: no event");
            assert_eq!(
                words,
                console_words.iter().map(|&w| Some(w)).collect::<Vec<_>>(),
                "case {k}: the put landed"
            );
        }
    }
}

/// The words of `seeded` at the addresses of `watch`.
fn seeded_words(watch: &[u64], seeded: &[(u64, u32)]) -> Vec<Option<u32>> {
    watch
        .iter()
        .map(|&at| seeded.iter().find(|&&(a, _)| a == at).map(|&(_, w)| w))
        .collect()
}
