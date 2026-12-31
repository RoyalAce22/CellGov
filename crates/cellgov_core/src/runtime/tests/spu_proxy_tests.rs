//! The order in which stores give the parameters of a proxy command, the
//! commands that the model refuses, and the state after a completed get.

use cellgov_dma::MfcCommandError;
use cellgov_exec::MfcPage;
use cellgov_mem::{GuestMemory, OwnedBytes, PageSize, Region, RegionAccess, RegisterWord};

use super::super::spu_area::WrittenBytes;
use super::super::spu_privilege_1::tests::{runtime, runtime_with_spe, AT, SPU};
use super::*;

const LSA: ProxyRegister = ProxyRegister::LocalStoreAddress;
const EA: ProxyRegister = ProxyRegister::EffectiveAddress;
const COMMAND: ProxyRegister = ProxyRegister::Command;

// The registers of the 32-bit stores.
const EAH: ProxyRegister = ProxyRegister::EffectiveAddressHigh;
const EAL: ProxyRegister = ProxyRegister::EffectiveAddressLow;
const SIZE: ProxyRegister = ProxyRegister::SizeAndTag;
const OPCODE: ProxyRegister = ProxyRegister::CommandStatus;

/// The state after stores to `registers` in order, of the values 1, 2, 3
/// and up.
fn stored(registers: &[ProxyRegister]) -> ProxyCommands {
    let mut commands = ProxyCommands::default();
    for (value, &register) in (1..).zip(registers) {
        commands.store(register, value);
    }
    commands
}

#[test]
fn only_stores_in_the_order_of_the_addresses_give_a_command() {
    let command = |lsa, ea, command| ProxySequence::Command { lsa, ea, command };
    let words = |high: u64, low: u64| high << 32 | low;
    let rows: [(&[ProxyRegister], ProxySequence); 23] = [
        (&[LSA, EA, COMMAND], command(1, 2, 3)),
        (
            &[LSA, EAH, EAL, SIZE, OPCODE],
            command(1, words(2, 3), words(4, 5)),
        ),
        // [CBEA p:82 s:8.1.6] MFC_EAH is 0 when no store writes it.
        (&[LSA, EAL, SIZE, OPCODE], command(1, 2, words(3, 4))),
        (&[LSA, EA, SIZE, OPCODE], command(1, 2, words(3, 4))),
        (&[LSA, EAH, EAL, COMMAND], command(1, words(2, 3), 4)),
        // [CBEA p:84 s:8.2] The high word of the address comes first.
        (&[LSA, EAL, EAH, SIZE, OPCODE], ProxySequence::Empty),
        (&[LSA, EAH, SIZE, OPCODE], ProxySequence::Empty),
        (&[LSA, EAH, EAH, EAL, COMMAND], ProxySequence::Empty),
        (&[LSA, EAH, EA, COMMAND], ProxySequence::Empty),
        (&[LSA, EA, EAL, COMMAND], ProxySequence::Empty),
        (&[LSA, EA, OPCODE], ProxySequence::Empty),
        (&[LSA, EA, OPCODE, SIZE], ProxySequence::Empty),
        (&[LSA, EA, SIZE, SIZE, OPCODE], ProxySequence::Empty),
        (&[LSA, EA, SIZE, COMMAND], ProxySequence::Empty),
        (&[LSA, EA, SIZE, OPCODE, OPCODE], ProxySequence::Empty),
        // The query mask is no parameter.
        (
            &[LSA, ProxyRegister::QueryMask, EA, COMMAND],
            command(1, 3, 4),
        ),
        // Nor is the query type.
        (
            &[LSA, EA, ProxyRegister::QueryType, COMMAND],
            command(1, 2, 4),
        ),
        // A second local store address starts again.
        (&[LSA, EA, LSA, EA, COMMAND], command(3, 4, 5)),
        (&[EA, COMMAND], ProxySequence::Empty),
        (&[LSA, COMMAND], ProxySequence::Empty),
        (&[LSA, COMMAND, EA], ProxySequence::Empty),
        (&[LSA, EA, EA, COMMAND], ProxySequence::Empty),
        (&[LSA, EA, COMMAND, COMMAND], ProxySequence::Empty),
    ];
    for (registers, sequence) in rows {
        assert_eq!(stored(registers).sequence, sequence, "{registers:?}");
    }
}

#[test]
fn a_command_with_a_wrong_parameter_is_refused_with_the_mfcs_error() {
    let rt = runtime();
    // The size, the tag, the local store address and the effective address.
    let rows = [
        ((24, 0, 0, 0), MfcCommandError::SizeUnaligned(24)),
        ((0x4010, 0, 0, 0), MfcCommandError::SizeTooLarge(0x4010)),
        ((16, 32, 0, 0), MfcCommandError::ReservedTagBits(32)),
        (
            (16, 0, 8, 8),
            MfcCommandError::LocalStoreUnaligned { lsa: 8, size: 16 },
        ),
        (
            (16, 0, 0, 8),
            MfcCommandError::AddressLowBitsDiffer { lsa: 0, ea: 8 },
        ),
        // The effective address is all 64 bits.
        (
            (16, 0, 0, 0x1_0000_0008),
            MfcCommandError::AddressLowBitsDiffer {
                lsa: 0,
                ea: 0x1_0000_0008,
            },
        ),
    ];
    for ((size, tag, lsa, ea), error) in rows {
        let mut area = rt.spu_areas.0[&SPU].clone();
        let command = size << 48 | tag << 32 | 0x40;
        area.proxy.sequence = ProxySequence::Command { lsa, ea, command };
        let refusal = rt.next_spu_proxy_transfer(SPU, &area).unwrap_err();
        assert_eq!(refusal, SpuAreaRefusal::ProxyParameter(error));
    }
}

#[test]
fn a_get_from_the_area_of_an_spu_is_refused() {
    let mut rt = runtime_with_spe(40);
    let area = rt.spu_areas.0.get_mut(&SPU).unwrap();
    area.translate = |_, _, _, _| {
        Ok(MfcPage {
            ea: 0,
            ra: AT.area,
            len: 0x8_0000,
            caching_inhibited: false,
            entry_writes: Vec::new(),
        })
    };
    // The effective address, the local store address and the size.
    let rows = [
        // The local store, which no store wrote.
        (0, 0, 16),
        // A command that ends where the local store ends is inside it.
        (0, 0x3_FFF0, 16),
        // Prxy_QueryMask.
        (0x4_321C, 0xC, 4),
        // A command that ends where its page ends does not cross it.
        (0x7_FFF0, 0, 16),
    ];
    for (ea, lsa, size) in rows {
        let mut area = rt.spu_areas.0[&SPU].clone();
        let command = size << 48 | 0x40;
        area.proxy.sequence = ProxySequence::Command { lsa, ea, command };
        assert_eq!(
            rt.next_spu_proxy_transfer(SPU, &area),
            Err(SpuAreaRefusal::ProxyUnmodelled(
                "its main storage is in the area of an SPU"
            )),
            "{ea:#x} {lsa:#x}"
        );
    }
}

#[test]
fn a_get_whose_real_address_gives_no_bytes_is_refused() {
    let mut rt = runtime_with_spe(40);
    // The search uses the translator of the runtime's own area.
    rt.spu_areas.0.get_mut(&SPU).unwrap().translate = |_, _, _, _| {
        Ok(MfcPage {
            ea: 0,
            ra: 0x1000,
            len: 0x1000,
            caching_inhibited: false,
            entry_writes: Vec::new(),
        })
    };
    // The real address of the source of a get of 16 bytes from `ea`.
    let source = |rt: &Runtime, ea| {
        let mut area = rt.spu_areas.0[&SPU].clone();
        area.proxy.sequence = ProxySequence::Command {
            lsa: 0,
            ea,
            command: 16 << 48 | 0x40,
        };
        rt.next_spu_proxy_transfer(SPU, &area)
            .map(|transfer| transfer.whole.source().start().raw())
    };
    let refused = Err(SpuAreaRefusal::ProxyUnmodelled(
        "the memory does not give the bytes at its real address",
    ));
    assert_eq!(source(&rt, 0), refused, "no memory");

    // Memory at the address, of which a device owns the 8 bytes at 0x1080.
    const FILE: u64 = 0x8000_0000;
    let region = Region::new(0, 0x4000, "main", PageSize::Page4K);
    let mut memory = GuestMemory::from_regions(vec![region]).unwrap();
    memory.declare_unmodelled(FILE, 0x1000).unwrap();
    memory
        .declare_registers(&[(FILE, RegisterWord::UNKNOWN)], |_, _, _, _| false)
        .unwrap();
    memory
        .declare_register_owner(FILE, |_| {
            OwnedBytes::Range(ByteRange::new(GuestAddr::new(0x1080), 8).unwrap())
        })
        .unwrap();
    rt.memory = memory;
    assert_eq!(source(&rt, 0x70), Ok(0x1070), "up to the owned bytes");
    assert_eq!(source(&rt, 0x80), refused, "owned bytes");
}

#[test]
fn a_put_needs_a_write_or_an_earlier_get_for_each_byte_that_it_reads() {
    /// The queue of an outstanding get of this MFC, or the MFC of another
    /// unit.
    #[derive(Debug, Clone, Copy)]
    enum By {
        Spu,
        Proxy,
        Other,
    }
    use By::{Other, Proxy, Spu};
    const PUT: u64 = 0x20;
    const PUTF: u64 = 0x22;
    let mut rt = runtime_with_spe(40);
    let (size, access) = (PageSize::Page4K, RegionAccess::ReadWrite);
    rt.memory
        .install_region_with_access(0, 0x1000, "main", size, access)
        .unwrap();
    rt.spu_areas.0.get_mut(&SPU).unwrap().translate = |_, _, _, _| {
        Ok(MfcPage {
            ea: 0,
            ra: 0,
            len: 0x1000,
            caching_inhibited: false,
            entry_writes: Vec::new(),
        })
    };
    let early = SpuAreaRefusal::ProxyUnmodelled(
        "it can read the local store before a queued get writes it",
    );
    let nothing = |byte| Err(SpuAreaRefusal::ProxyLocalStore(byte));
    // Each row gives these, in order:
    // - the count of bytes from 0 that a store wrote;
    // - the issuer of an outstanding get, and its count of bytes from 0;
    // - the opcode and the size of the put;
    // - the result of the check.
    let rows = [
        (0, None, (PUT, 16), nothing(0)),
        (8, None, (PUT, 16), nothing(8)),
        (16, None, (PUT, 16), Ok(())),
        (0, Some((Other, 256)), (PUT, 16), nothing(0)),
        (0, Some((Spu, 128)), (PUT, 128), Ok(())),
        (0, Some((Proxy, 256)), (PUT, 256), Err(early)),
        (0, Some((Proxy, 256)), (PUTF, 256), Ok(())),
        // [CBEA p:54 s:7.1] Table 7-2: the fence orders only the commands of its own queue.
        (0, Some((Spu, 256)), (PUTF, 256), Err(early)),
        (0, Some((Proxy, 128)), (PUTF, 256), nothing(128)),
        (128, Some((Proxy, 128)), (PUT, 256), nothing(128)),
    ];
    for (written, get, (opcode, size), expected) in rows {
        let mut area = rt.spu_areas.0[&SPU].clone();
        area.proxy.sequence = ProxySequence::Command {
            lsa: 0,
            ea: 0,
            command: size << 48 | opcode,
        };
        if written > 0 {
            area.written.insert(0, written);
        }
        rt.dma_queue = cellgov_dma::DmaQueue::new();
        if let Some((queue, len)) = get {
            let bytes = ByteRange::new(GuestAddr::new(0), len).unwrap();
            let request = DmaRequest::new(DmaDirection::Get, bytes, bytes, area.unit).unwrap();
            let request = request.with_tag_id(MfcTagId::new(0).unwrap());
            let request = match queue {
                Spu => request,
                Proxy => request.with_proxy_queue(),
                Other => {
                    let other = cellgov_event::UnitId::new(area.unit.raw() + 1);
                    DmaRequest::new(DmaDirection::Get, bytes, bytes, other).unwrap()
                }
            };
            let completion = DmaCompletion::new(request, cellgov_time::GuestTicks::new(10));
            rt.dma_queue.enqueue(completion, None);
        }
        let checked = rt.next_spu_proxy_transfer(SPU, &area).map(|_| ());
        assert_eq!(checked, expected, "{written} {get:?} {opcode:#x} {size}");
    }
}

#[test]
fn each_transfer_opcode_gives_its_form_and_only_an_s_form_starts_the_spu() {
    use DmaDirection::{Get, Put};
    use MfcOrdering::{Fence, None as Free, TagBarrier};
    // [CBEA p:54 s:7.1] Table 7-2: the put commands, get, gets and getf.
    // [CBEA p:55 s:7.1] Table 7-2: getb, getfs, getbs and getl.
    // The f forms have a fence, and the b forms have a barrier. The s forms
    // start the SPU. The r forms give a hint to the cache.
    let rows = [
        (0x20, Some((Put, Free)), false),
        (0x21, Some((Put, TagBarrier)), false),
        (0x22, Some((Put, Fence)), false),
        (0x24, None, false),
        (0x28, Some((Put, Free)), true),
        (0x29, Some((Put, TagBarrier)), true),
        (0x2A, Some((Put, Fence)), true),
        (0x30, Some((Put, Free)), false),
        (0x31, Some((Put, TagBarrier)), false),
        (0x32, Some((Put, Fence)), false),
        (0x40, Some((Get, Free)), false),
        (0x41, Some((Get, TagBarrier)), false),
        (0x42, Some((Get, Fence)), false),
        (0x44, None, false),
        (0x48, Some((Get, Free)), true),
        (0x49, Some((Get, TagBarrier)), true),
        (0x4A, Some((Get, Fence)), true),
    ];
    for (opcode, form, starts) in rows {
        let cmd = MfcCmd::new(opcode);
        assert_eq!(transfer_form(cmd), form, "{opcode:#x}");
        assert_eq!(starts_spu(cmd), starts, "{opcode:#x}");
    }
}

#[test]
fn only_the_last_part_of_an_s_get_starts_the_spu_and_each_part_shows_its_bytes() {
    const GET: u32 = 0x40;
    const GETS: u32 = 0x48;
    for (word, started) in [(GET, false), (GETS, true)] {
        let mut rt = runtime();
        let unit = rt.spu_areas.0[&SPU].unit;
        // `last` says whether the get holds the slot of its command. Only the
        // last part of a command holds it.
        let get = |at, last| {
            let bytes = ByteRange::new(GuestAddr::new(at), 16).unwrap();
            let request = DmaRequest::new(DmaDirection::Get, bytes, bytes, unit).unwrap();
            let request = request.with_command_word(word);
            let request = if last {
                request
            } else {
                request.without_slot()
            };
            DmaCompletion::new(request, cellgov_time::GuestTicks::new(1))
        };
        for (at, last) in [(0, false), (0x100, true)] {
            rt.note_spu_area_get(&get(at, last), &[0x5A; 16]);
            let starts = started && last;
            assert_eq!(rt.spu_areas.0[&SPU].started, starts, "{word:#x} {at:#x}");
            let window = ByteRange::new(GuestAddr::new(AT.area + at), 16).unwrap();
            let shown = rt.memory.read(window).unwrap();
            assert_eq!(shown[..], [0x5A; 16], "{word:#x} {at:#x}");
        }
        let written = rt.spu_areas.0[&SPU].written.clone();
        let mut landed = WrittenBytes::default();
        landed.insert(0, 16);
        landed.insert(0x100, 0x110);
        assert_eq!(written, landed, "{word:#x}");
        for site in [
            "runtime.spu_proxy_start_refused",
            "runtime.spu_area_projection_failed",
        ] {
            let logged = rt.lv2_host.invariant_break_site_count(site);
            assert_eq!(logged, 0, "{word:#x}: {site}");
        }
    }
}

#[test]
fn each_command_takes_a_free_entry_and_a_ninth_command_is_refused() {
    let mut rt = runtime();
    let mut area = rt.spu_areas.0[&SPU].clone();
    let lsa = 0;
    let command = 16 << 48 | 0x40;
    area.proxy.sequence = ProxySequence::Command {
        lsa,
        ea: 0,
        command,
    };
    let bytes = ByteRange::new(GuestAddr::new(0), 16).unwrap();
    let request = DmaRequest::new(DmaDirection::Get, bytes, bytes, area.unit).unwrap();
    // The commands of the SPU's own queue take no entry of the proxy queue.
    for _ in 0..8 {
        let own = DmaCompletion::new(request, cellgov_time::GuestTicks::new(1));
        rt.dma_queue.enqueue(own, None);
    }
    let request = request.with_proxy_queue();
    let segment = SpuAreaRefusal::ProxyTranslation(cellgov_exec::MfcTranslationError::Unmodelled {
        ea: 0,
        what: "no enabled SPE holds the SPU",
    });
    let full = SpuAreaRefusal::ProxyUnmodelled("the queue is full");
    // Facts: `hw.mfc.proxy_command_queue.depth`.
    for queued in 0..=8_u64 {
        // [CBEA p:87 s:8.3.2] E is bit 0 of MFC_QStatus, and bits 16:31 count the free entries, with 0 for a full queue.
        let empty = if queued == 0 { 0x8000_0000 } else { 0 };
        let status = rt.spu_proxy_word(&area, ProxyRegister::QueueStatus);
        let expected = (empty | (8 - queued), 0xFFFF_FFFF);
        assert_eq!(status, expected, "{queued} commands");
        let refusal = rt.next_spu_proxy_transfer(SPU, &area).unwrap_err();
        let expected = if queued < 8 { segment } else { full };
        assert_eq!(refusal, expected, "{queued} commands");
        let completion = DmaCompletion::new(request, cellgov_time::GuestTicks::new(1));
        rt.dma_queue.enqueue(completion, None);
    }
}
