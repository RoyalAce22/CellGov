//! The guest fault codes the SPU unit yields in `FaultKind::Guest`.

use crate::exec::SpuFault;
use crate::state;
use cellgov_diag::{Gap, System};
use cellgov_effects::FaultKind;
use cellgov_exec::ChannelPort;

/// A fetch or an access outside local store.
///
/// The detail holds the low 16 bits of the faulting address. [`LocalDiagnostics`] holds the full address:
///
/// - `pc` for an instruction fetch.
/// - `faulting_ea` for a load or store.
///
/// [`LocalDiagnostics`]: cellgov_exec::LocalDiagnostics
///
/// [CBE-Handbook p:64 s:3.1.1 Local Store] Local store holds 256 KB, so an address inside it needs 18 bits.
pub(crate) const FAULT_LS_OUT_OF_RANGE: u32 = 0x0002_0000;
pub(crate) const FAULT_UNSUPPORTED_CHANNEL: u32 = 0x0003_0000;
/// An MFC command the model has no arm for.
///
/// The detail is the command word the guest wrote; its opcode sits in
/// the low byte, so the masked detail still names the command.
///
/// [CBE-Handbook p:457 s:17.9.6 MFC Class ID and MFC Command Opcode Channel] The word written to this channel carries the transfer and replacement class ids in its high half and the MFC command opcode in its low byte.
pub(crate) const FAULT_UNSUPPORTED_MFC_CMD: u32 = 0x0004_0000;
/// An SPU instruction CellGov does not implement. The detail is the
/// instruction's row in [`cellgov_ps3_abi::hw::spu_isa::SPU_OPCODE_MAP`], which
/// [`describe_guest_fault`] names. A word that is not an SPU instruction
/// is not a fault: it stops the SPU.
pub(crate) const FAULT_UNIMPLEMENTED_INSN: u32 = 0x0005_0000;
/// A refused `rchcnt`, distinct from a refused `rdch` / `wrch` on the
/// same channel.
pub(crate) const FAULT_UNSUPPORTED_CHANNEL_COUNT: u32 = 0x0006_0000;
// Keep the classes 0x0007_0000 to 0x0009_0000 unused, so an old code with one of them decodes as
// no current fault. Translation failures use MFC exceptions outside this fault code table.
/// A channel access whose stall no event can end. The detail is the
/// channel number.
pub(crate) const FAULT_CHANNEL_STALL: u32 = 0x000A_0000;
/// A tag-status update request with a reserved value. The detail is the
/// low 16 bits of the value the guest wrote.
pub(crate) const FAULT_RESERVED_TAG_UPDATE: u32 = 0x000B_0000;
/// A conversion whose scale is undefined. The detail is the I8 field.
pub(crate) const FAULT_UNDEFINED_CONVERSION_SCALE: u32 = 0x000C_0000;
/// An atomic command whose line holds a device-owned byte. The detail is
/// the low 16 bits of that byte's address. [`LocalDiagnostics`] carries
/// the whole address as `faulting_ea` and `faulting_ra`.
///
/// [`LocalDiagnostics`]: cellgov_exec::LocalDiagnostics
pub(crate) const FAULT_DEVICE_OWNED_LINE: u32 = 0x000D_0000;
/// A load or a fetch of a local-store byte that nothing wrote. The detail
/// is the low 16 bits of the byte's address, and [`LocalDiagnostics`]
/// carries the whole address as `faulting_ea`.
///
/// [`LocalDiagnostics`]: cellgov_exec::LocalDiagnostics
pub(crate) const FAULT_UNWRITTEN_LOCAL_STORE: u32 = 0x000E_0000;
/// An MFC command of an SPU behind an area that CellGov does not run. The
/// detail is the low 16 bits of the command word, which hold the opcode.
/// [`LocalDiagnostics`] carries the reason as `mfc_refusal`.
///
/// [`LocalDiagnostics`]: cellgov_exec::LocalDiagnostics
pub(crate) const FAULT_REFUSED_MFC_CMD: u32 = 0x000F_0000;
/// A write to `SPU_WrDec` while `MFC_CNTL` halts the decrementer. The
/// detail is the low 16 bits of the count.
pub(crate) const FAULT_DECREMENTER_HALTED: u32 = 0x0010_0000;
/// A use of a channel word that no source gives. The detail is the channel
/// number, with [`UNSOURCED_CHANNEL_DATA`] set for the data of the channel
/// and clear for its count.
pub(crate) const FAULT_UNSOURCED_CHANNEL: u32 = 0x0011_0000;

/// The detail bit that names the data of a channel. A channel number holds
/// 7 bits, so it cannot reach this bit.
const UNSOURCED_CHANNEL_DATA: u32 = 0x100;

/// The half of a fault code that carries the detail.
///
/// The boot fault report reads the class from the high half of the code.
pub(crate) const FAULT_DETAIL_MASK: u32 = 0xFFFF;

/// Every class this crate raises, so the layout checks and the layout
/// tests cover one set.
const EVERY_FAULT_CLASS: [u32; 13] = [
    FAULT_LS_OUT_OF_RANGE,
    FAULT_UNSUPPORTED_CHANNEL,
    FAULT_UNSUPPORTED_MFC_CMD,
    FAULT_UNIMPLEMENTED_INSN,
    FAULT_UNSUPPORTED_CHANNEL_COUNT,
    FAULT_CHANNEL_STALL,
    FAULT_RESERVED_TAG_UPDATE,
    FAULT_UNDEFINED_CONVERSION_SCALE,
    FAULT_DEVICE_OWNED_LINE,
    FAULT_UNWRITTEN_LOCAL_STORE,
    FAULT_REFUSED_MFC_CMD,
    FAULT_DECREMENTER_HALTED,
    FAULT_UNSOURCED_CHANNEL,
];

// The debug assertion in `guest_fault` compiles out under `--release`,
// so the layout is also checked here at compile time.
const _: () = {
    assert!(
        state::SPU_LS_SIZE as u32 > FAULT_DETAIL_MASK,
        "a local store inside the detail field would leave nothing to mask",
    );
    let mut i = 0;
    while i < EVERY_FAULT_CLASS.len() {
        assert!(
            EVERY_FAULT_CLASS[i] & FAULT_DETAIL_MASK == 0,
            "a fault class reaches into the detail field",
        );
        let mut j = i + 1;
        while j < EVERY_FAULT_CLASS.len() {
            assert!(
                EVERY_FAULT_CLASS[i] != EVERY_FAULT_CLASS[j],
                "two fault classes share a code",
            );
            j += 1;
        }
        i += 1;
    }
};

/// The class and detail each [`SpuFault`] reports.
pub(crate) fn guest_fault_for(fault: SpuFault) -> FaultKind {
    match fault {
        SpuFault::LsOutOfRange(a) => guest_fault(FAULT_LS_OUT_OF_RANGE, a),
        SpuFault::UnsupportedChannel { channel, .. } => {
            guest_fault(FAULT_UNSUPPORTED_CHANNEL, channel as u32)
        }
        SpuFault::UnsupportedMfcCommand(c) => guest_fault(FAULT_UNSUPPORTED_MFC_CMD, c),
        SpuFault::UnsupportedChannelCount(channel) => {
            guest_fault(FAULT_UNSUPPORTED_CHANNEL_COUNT, channel as u32)
        }
        SpuFault::ChannelStall(channel) => guest_fault(FAULT_CHANNEL_STALL, u32::from(channel)),
        SpuFault::ReservedTagUpdate(value) => guest_fault(FAULT_RESERVED_TAG_UPDATE, value),
        SpuFault::UndefinedConversionScale(imm) => {
            guest_fault(FAULT_UNDEFINED_CONVERSION_SCALE, u32::from(imm))
        }
        SpuFault::DeviceOwnedLine(addr) => guest_fault(FAULT_DEVICE_OWNED_LINE, addr as u32),
        SpuFault::UnwrittenLocalStore(addr) => guest_fault(FAULT_UNWRITTEN_LOCAL_STORE, addr),
        SpuFault::RefusedMfcCommand(command) => guest_fault(FAULT_REFUSED_MFC_CMD, command.word),
        SpuFault::DecrementerHalted(count) => guest_fault(FAULT_DECREMENTER_HALTED, count),
        SpuFault::UnsourcedChannel(ChannelPort::Count(channel)) => {
            guest_fault(FAULT_UNSOURCED_CHANNEL, u32::from(channel))
        }
        SpuFault::UnsourcedChannel(ChannelPort::Data(channel)) => guest_fault(
            FAULT_UNSOURCED_CHANNEL,
            UNSOURCED_CHANNEL_DATA | u32::from(channel),
        ),
    }
}

/// The part of the SPU that CellGov does not model, or `None` for a fault of
/// another cause.
///
/// The code of a refused MFC command does not hold the reason.
pub fn fault_gap(fault: FaultKind) -> Option<Gap> {
    let FaultKind::Guest(code) = fault else {
        return None;
    };
    let spu = |thing| Gap::not_modelled(System::Spu, thing);
    Some(match code & !FAULT_DETAIL_MASK {
        FAULT_UNSUPPORTED_CHANNEL => spu("an SPU channel"),
        FAULT_UNSUPPORTED_MFC_CMD | FAULT_REFUSED_MFC_CMD => spu("an MFC command"),
        FAULT_UNIMPLEMENTED_INSN => spu("an SPU instruction"),
        FAULT_UNSUPPORTED_CHANNEL_COUNT => spu("the count of an SPU channel"),
        FAULT_CHANNEL_STALL => spu("the stall of an SPU channel").when("no event can end it"),
        FAULT_RESERVED_TAG_UPDATE => {
            spu("a tag-status update request").when("its value is reserved")
        }
        FAULT_UNDEFINED_CONVERSION_SCALE => spu("an SPU conversion").when("its scale is undefined"),
        FAULT_DEVICE_OWNED_LINE => {
            spu("the value of a byte that a device owns").when("an atomic command reads it")
        }
        FAULT_UNWRITTEN_LOCAL_STORE => spu("the value of a local store byte that nothing wrote"),
        FAULT_DECREMENTER_HALTED => {
            spu("a write to SPU_WrDec").when("MFC_CNTL halts the decrementer")
        }
        FAULT_UNSOURCED_CHANNEL => spu("the word of an SPU channel"),
        _ => return None,
    })
}

/// A reader's name for an SPU guest fault code, or `None` for a code
/// this crate does not raise. An unimplemented instruction is named by
/// its mnemonic.
pub fn describe_guest_fault(code: u32) -> Option<String> {
    let detail = code & FAULT_DETAIL_MASK;
    let name = match code & !FAULT_DETAIL_MASK {
        FAULT_UNIMPLEMENTED_INSN => {
            let mnemonic = cellgov_ps3_abi::hw::spu_isa::SPU_OPCODE_MAP
                .get(detail as usize)
                .map_or("<unknown row>", |row| row.mnemonic);
            return Some(format!("SPU_UNIMPLEMENTED_INSN ({mnemonic})"));
        }
        FAULT_LS_OUT_OF_RANGE => "SPU_LS_OUT_OF_RANGE",
        FAULT_UNSUPPORTED_CHANNEL => "SPU_UNSUPPORTED_CHANNEL",
        FAULT_UNSUPPORTED_MFC_CMD => "SPU_UNSUPPORTED_MFC_CMD",
        FAULT_UNSUPPORTED_CHANNEL_COUNT => "SPU_UNSUPPORTED_CHANNEL_COUNT",
        FAULT_CHANNEL_STALL => "SPU_CHANNEL_STALL",
        FAULT_RESERVED_TAG_UPDATE => "SPU_RESERVED_TAG_UPDATE",
        FAULT_UNDEFINED_CONVERSION_SCALE => "SPU_UNDEFINED_CONVERSION_SCALE",
        FAULT_DEVICE_OWNED_LINE => "SPU_DEVICE_OWNED_LINE",
        FAULT_UNWRITTEN_LOCAL_STORE => "SPU_UNWRITTEN_LOCAL_STORE",
        FAULT_REFUSED_MFC_CMD => "SPU_REFUSED_MFC_CMD",
        FAULT_DECREMENTER_HALTED => "SPU_DECREMENTER_HALTED",
        FAULT_UNSOURCED_CHANNEL => "SPU_UNSOURCED_CHANNEL",
        _ => return None,
    };
    Some(format!("{name} (detail=0x{detail:04x})"))
}

/// One guest fault: `class` in the high half of the code, `detail`
/// masked into the low half.
///
/// The mask keeps a guest-chosen detail out of the class half; see
/// [`FAULT_DETAIL_MASK`]. The assertion covers a class added after
/// [`EVERY_FAULT_CLASS`].
pub(crate) fn guest_fault(class: u32, detail: u32) -> FaultKind {
    debug_assert!(
        class & FAULT_DETAIL_MASK == 0,
        "fault class 0x{class:08x} reaches into the detail field",
    );
    FaultKind::Guest(class | (detail & FAULT_DETAIL_MASK))
}

#[cfg(test)]
#[path = "tests/fault_code_tests.rs"]
mod fault_code_tests;

#[cfg(test)]
#[path = "tests/describe_fault_tests.rs"]
mod describe_fault_tests;
