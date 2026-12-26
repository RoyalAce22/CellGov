//! The order in which stores give the parameters of a proxy command, the
//! commands that the model refuses, and the state after a completed get.

use cellgov_dma::MfcCommandError;
use cellgov_lv1::SpeChange;
use cellgov_mem::{GuestMemory, OwnedBytes, PageSize, Region, RegisterWord};
use cellgov_ps3_abi::hw::spu_privilege_1::MFC_DSISR_OFFSET;

use super::super::spaces::AddressSpaceId;
use super::super::spu_area::WrittenBytes;
use super::super::spu_privilege_1::tests::{runtime, runtime_with_spe, AT, SPU};
use super::*;

const LSA: ProxyRegister = ProxyRegister::LocalStoreAddress;
const EA: ProxyRegister = ProxyRegister::EffectiveAddress;
const COMMAND: ProxyRegister = ProxyRegister::Command;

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
    let rows: [(&[ProxyRegister], ProxySequence); 8] = [
        (&[LSA, EA, COMMAND], command(1, 2, 3)),
        // The query mask is no parameter.
        (
            &[LSA, ProxyRegister::QueryMask, EA, COMMAND],
            command(1, 3, 4),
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
        // Prxy_QueryMask, which no source gives.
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
            .map(|(request, _)| request.source().start().raw())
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
fn each_get_opcode_gives_its_ordering_and_only_an_s_form_starts_the_spu() {
    // [CBEA p:54 s:7.1] Table 7-2: put, get, gets and getf.
    // [CBEA p:55 s:7.1] Table 7-2: getb, getfs, getbs and getl.
    // The f forms have a fence, and the b forms have a barrier. The s forms
    // start the SPU.
    let rows = [
        (0x20, None, false),
        (0x40, Some(MfcOrdering::None), false),
        (0x41, Some(MfcOrdering::TagBarrier), false),
        (0x42, Some(MfcOrdering::Fence), false),
        (0x44, None, false),
        (0x48, Some(MfcOrdering::None), true),
        (0x49, Some(MfcOrdering::TagBarrier), true),
        (0x4A, Some(MfcOrdering::Fence), true),
    ];
    for (opcode, ordering, starts) in rows {
        let cmd = MfcCmd::new(opcode);
        assert_eq!(get_ordering(cmd), ordering, "{opcode:#x}");
        assert_eq!(starts_spu(cmd), starts, "{opcode:#x}");
    }
}

#[test]
fn only_a_get_that_starts_the_spu_unmaps_privilege_1_and_no_get_reaches_an_spu_taken_back() {
    const GET: u32 = 0x40;
    const GETS: u32 = 0x48;
    const SPE: u64 = 40;
    for (word, started) in [(GET, false), (GETS, true)] {
        let mut rt = runtime_with_spe(SPE);
        let unit = rt.spu_areas.0[&SPU].unit;
        let get = |at| {
            let bytes = ByteRange::new(GuestAddr::new(at), 16).unwrap();
            let request = DmaRequest::new(DmaDirection::Get, bytes, bytes, unit).unwrap();
            let request = request.with_command_word(word);
            DmaCompletion::new(request, cellgov_time::GuestTicks::new(1))
        };
        let at = GuestAddr::new(AT.privilege_1 + MFC_DSISR_OFFSET);
        let dsisr = ByteRange::new(at, 8).unwrap();
        // The first get that starts the SPU unmaps the window, and the
        // second one finds it unmapped.
        for at in [0, 0x100] {
            rt.note_spu_area_get(&get(at), &[0x5A; 16]);
            assert_eq!(rt.spu_areas.0[&SPU].proxy.started, started, "{word:#x}");
            assert_eq!(
                rt.memory.read(dsisr).is_none(),
                started,
                "{word:#x} {at:#x}"
            );
        }
        let written = rt.spu_areas.0[&SPU].written.clone();
        let mut landed = WrittenBytes::default();
        landed.insert(0, 16);
        landed.insert(0x100, 0x110);
        assert_eq!(written, landed, "{word:#x}");

        rt.hypervisor
            .apply_change_unchecked(SpeChange::Destructed(SPE).into());
        rt.route_spu_area_stores(AddressSpaceId::BOOT, &[]);
        rt.note_spu_area_get(&get(0x200), &[0x5A; 16]);
        assert_eq!(rt.spu_areas.0[&SPU].written, written, "{word:#x}");
        for site in [
            "runtime.spu_privilege_1_window_missing",
            "runtime.spu_area_projection_failed",
        ] {
            let logged = rt.lv2_host.invariant_break_site_count(site);
            assert_eq!(logged, 0, "{word:#x}: {site}");
        }
    }
}

#[test]
fn a_ninth_command_is_refused() {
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
    for queued in 0..=8 {
        let refusal = rt.next_spu_proxy_transfer(SPU, &area).unwrap_err();
        let expected = if queued < 8 { segment } else { full };
        assert_eq!(refusal, expected, "{queued} commands");
        let completion = DmaCompletion::new(request, cellgov_time::GuestTicks::new(1));
        rt.dma_queue.enqueue(completion, None);
    }
}
