//! The registers of an SPE's privilege 2 area, and the bits that the kernel
//! keeps of the registers it loads.
//!
//! The problem-state register offsets are in [`super::spu`] and
//! [`super::spu_proxy`].
//!
//! Facts: `topic:hw.spu.area_registers`.

use super::spu::{
    event, MFC_ATOMIC_STAT_G, MFC_ATOMIC_STAT_S, MFC_ATOMIC_STAT_U, MFC_CMD, MFC_RD_ATOMIC_STAT,
    MFC_RD_LIST_STALL_STAT, MFC_RD_TAG_STAT, MFC_SPU_QUEUE_DEPTH, MFC_WR_MSSYNC_REQ,
    MFC_WR_TAG_MASK, MFC_WR_TAG_UPDATE, SPU_RD_EVENT_STAT, SPU_RD_IN_MBOX, SPU_RD_SIG_NOTIFY_1,
    SPU_RD_SIG_NOTIFY_2, SPU_WR_DEC, SPU_WR_EVENT_MASK, SPU_WR_OUT_INTR_MBOX, SPU_WR_OUT_MBOX,
    SPU_WR_SRR0,
};

/// `MFC_CNTL`'s offset in an SPE's privilege 2 area.
///
/// [CBEA p:228 s:15.10] MFC_CNTL is at offset x'03000' of the privilege 2 area.
pub const MFC_CNTL_OFFSET: u64 = 0x0_3000;

/// `SPU_Out_Intr_Mbox`'s offset in an SPE's privilege 2 area.
///
/// [CBEA p:231 s:15.12] SPU_Out_Intr_Mbox is at offset x'04000' of the privilege 2 area.
pub const SPU_OUT_INTR_MBOX_OFFSET: u64 = 0x0_4000;

const _: () = assert!(
    SPU_OUT_INTR_MBOX_OFFSET == crate::lv1::spe::mfc_control::SPU_OUT_INTR_MBOX_OFFSET,
    "the area and hypercall 167 name the same register"
);

/// `SPU_PrivCntl`'s offset in an SPE's privilege 2 area.
///
/// [CBEA p:234 s:16.1] SPU_PrivCntl is at offset x'04040' of the privilege 2 area.
pub const SPU_PRIV_CNTL_OFFSET: u64 = 0x0_4040;

/// `SPU_PrivCntl` Le: the SPU can take a request for an isolation load
/// (bit 61).
///
/// [CBEA p:234 s:16.1] Le 0 ignores an isolate load request, and 1 allows it.
pub const SPU_PRIV_CNTL_LE: u64 = 1 << (63 - 61);

/// `SPU_LSLR`'s offset in an SPE's privilege 2 area.
///
/// [CBEA p:235 s:16.2] SPU_LSLR is at offset x'04058' of the privilege 2 area.
pub const SPU_LSLR_OFFSET: u64 = 0x0_4058;

/// The parts of an SPE's privilege 2 area whose registers are
/// implementation-dependent, as name, first offset and end offset, in order
/// of offset.
///
/// The 4.93 kernel accesses the first and the last part when it saves and
/// restores an SPU. The CBE-Handbook names the context registers that a save
/// copies, and gives neither their offsets nor their bits.
///
/// The page gives the end of MFC_Cntl1_ImplRegs with a digit too many,
/// x'03FFFF'. The next row of its table starts at x'04000', so the end here
/// is x'03FFF'.
///
/// [CBEA p:187 s:12.1.2] MFC_CSR_ImplRegs is x'02000' to x'02FFF', MFC_Cntl1_ImplRegs starts at x'03008', and SPU_Out_Intr_Mbox is at x'04000'.
/// [CBEA p:188 s:12.1.2] PV2_ImplRegs is x'05000' to x'0FFFF'.
/// [CBE-Handbook p:128 s:5.3 Table 5-6] the registers from x'5000' of the privilege 2 area are for context save and restore.
/// [CBE-Handbook p:360 s:12.5] a save copies 96 doublewords of MFC_CQ_SR when the MFC queues hold a command, and then MFC_CSR_TSQ.
/// [CBE-Handbook p:361 s:12.5] a save then copies MFC_CSR_Cmd1, MFC_CSR_Cmd2 and MFC_CSR_ATO.
///
/// Facts: `hw.spu.area_save.queue_registers`,
/// `hw.spu.area_save.command_registers`.
pub const SPU_IMPLEMENTATION_REGISTERS: [(&str, u64, u64); 3] = [
    ("MFC_CSR_ImplRegs", 0x0_2000, 0x0_3000),
    ("MFC_Cntl1_ImplRegs", 0x0_3008, 0x0_4000),
    ("PV2_ImplRegs", 0x0_5000, 0x1_0000),
];

/// `SPU_Cfg`'s offset in an SPE's privilege 2 area.
///
/// [CBEA p:239 s:16.4] SPU_Cfg is at offset x'04078' of the privilege 2 area.
pub const SPU_CFG_OFFSET: u64 = 0x0_4078;

/// `SPU_ChnlIndex`'s offset in an SPE's privilege 2 area.
///
/// [CBEA p:236 s:16.3.1] SPU_ChnlIndex is at offset x'04060' of the privilege 2 area.
pub const SPU_CHNL_INDEX_OFFSET: u64 = 0x0_4060;

/// `SPU_ChnlCnt`'s offset in an SPE's privilege 2 area.
///
/// [CBEA p:238 s:16.3.3] SPU_ChnlCnt is at offset x'04068' of the privilege 2 area.
pub const SPU_CHNL_CNT_OFFSET: u64 = 0x0_4068;

/// `SPU_ChnlData`'s offset in an SPE's privilege 2 area.
///
/// [CBEA p:237 s:16.3.2] SPU_ChnlData is at offset x'04070' of the privilege 2 area.
pub const SPU_CHNL_DATA_OFFSET: u64 = 0x0_4070;

/// The value of `SPU_ChnlIndex` after lv1's reset: the channel of the last
/// table row that the reset walks.
///
/// Facts: `hw.spu.area_reset.channel_index`.
pub const SPU_CHNL_INDEX_RESET: u8 = SPU_WR_OUT_INTR_MBOX;

/// The data that CellGov takes for a channel through `SPU_ChnlData`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpuChannelData {
    /// A word that sets no other bit than these.
    Bits(u32),
    /// The word 0, while the channel holds nothing.
    Zero,
}

/// What `SPU_ChnlCnt` and `SPU_ChnlData` reach of one SPU channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpuChannelPort {
    /// The channel number.
    pub channel: u8,
    /// The count of the channel while it holds nothing. `None` for a
    /// channel whose count CellGov does not answer here.
    pub empty_count: Option<u32>,
    /// The data that a store can give. `None` for a channel whose data
    /// CellGov does not answer here.
    pub data: Option<SpuChannelData>,
    /// Whether lv1's reset stores the empty count.
    pub reset_count: bool,
    /// Whether lv1's reset stores the data 0.
    pub reset_data: bool,
}

/// A store of lv1's reset to one half of an SPU channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpuChannelReset {
    /// The store of a count through `SPU_ChnlCnt`.
    Count {
        /// The channel number.
        channel: u8,
        /// The count of the channel while it holds nothing.
        count: u32,
    },
    /// The store of the data 0 through `SPU_ChnlData`.
    Data {
        /// The channel number.
        channel: u8,
    },
}

/// The channel stores of lv1's reset, in the order of the stores. The reset
/// takes the message of `SPU_Out_Intr_Mbox` between the two lists.
///
/// Facts: `hw.spu.area_reset.channel_counts`,
/// `hw.spu.area_reset.channel_data`, `hw.spu.area_reset.channel_rows`,
/// `hw.spu.area_reset.take_back_channel_walks`.
pub const SPU_CHANNEL_RESETS: [&[SpuChannelReset]; 2] = {
    const fn count(channel: u8, count: u32) -> SpuChannelReset {
        SpuChannelReset::Count { channel, count }
    }
    const fn data(channel: u8) -> SpuChannelReset {
        SpuChannelReset::Data { channel }
    }
    [
        &[
            count(SPU_RD_EVENT_STAT, 0),
            data(SPU_WR_EVENT_MASK),
            count(SPU_RD_SIG_NOTIFY_1, 0),
            count(SPU_RD_SIG_NOTIFY_2, 0),
            data(SPU_WR_DEC),
            data(SPU_WR_SRR0),
            count(MFC_CMD, MFC_SPU_QUEUE_DEPTH),
            data(MFC_WR_TAG_MASK),
            count(MFC_WR_TAG_UPDATE, 1),
            data(MFC_RD_LIST_STALL_STAT),
            data(MFC_RD_ATOMIC_STAT),
            count(MFC_RD_TAG_STAT, 0),
        ],
        &[
            count(SPU_WR_OUT_MBOX, 1),
            count(SPU_RD_IN_MBOX, 0),
            count(SPU_WR_OUT_INTR_MBOX, 1),
        ],
    ]
};

/// Whether lv1's reset stores the count of `channel`, and whether it stores
/// its data.
const fn channel_resets(channel: u8) -> (bool, bool) {
    let (mut count, mut data) = (false, false);
    let mut list = 0;
    while list < SPU_CHANNEL_RESETS.len() {
        let mut at = 0;
        while at < SPU_CHANNEL_RESETS[list].len() {
            match SPU_CHANNEL_RESETS[list][at] {
                SpuChannelReset::Count { channel: row, .. } => count |= row == channel,
                SpuChannelReset::Data { channel: row } => data |= row == channel,
            }
            at += 1;
        }
        list += 1;
    }
    (count, data)
}

const fn channel_port(
    channel: u8,
    empty_count: Option<u32>,
    data: Option<SpuChannelData>,
) -> SpuChannelPort {
    let (reset_count, reset_data) = channel_resets(channel);
    SpuChannelPort {
        channel,
        empty_count,
        data,
        reset_count,
        reset_data,
    }
}

/// The channels that the kernel sets when it prepares an SPU, ascending.
///
/// [CBEA p:238 s:16.3.3] gives the initial counts of the channels, except
/// x'9'. The MFC_Cmd count is implementation-dependent there.
/// [CBEA p:143 s:9.10] the MFC_WrMSSyncReq count is 1 with no request outstanding.
///
/// Channels x'0' and x'1B' have reserved bits, and no source gives the state
/// that a store to a reserved bit leaves.
/// [CBEA p:29 s:1.5] an implementation drops a reserved bit or keeps its state.
/// [CBEA p:153 s:9.11.3] a read of the event mask gives the last word written, so the mask takes each bit.
///
/// Facts: `hw.spu.area_start.channel_values`, `hw.spu.area_start.channel_9`,
/// `hw.spu.area_reset.channel_counts`, `hw.spu.area_reset.channel_data`.
pub const SPU_CHANNEL_PORTS: &[SpuChannelPort] = {
    use SpuChannelData::{Bits, Zero};
    const WORD: Option<SpuChannelData> = Some(Bits(u32::MAX));
    const EVENTS: Option<SpuChannelData> = Some(Bits(event::ALL));
    const ATOMIC: Option<SpuChannelData> = Some(Bits(
        MFC_ATOMIC_STAT_G | MFC_ATOMIC_STAT_U | MFC_ATOMIC_STAT_S,
    ));
    &[
        channel_port(SPU_RD_EVENT_STAT, Some(0), EVENTS),
        channel_port(SPU_WR_EVENT_MASK, None, WORD),
        channel_port(SPU_RD_SIG_NOTIFY_1, Some(0), WORD),
        channel_port(SPU_RD_SIG_NOTIFY_2, Some(0), WORD),
        channel_port(MFC_WR_MSSYNC_REQ, Some(1), None),
        channel_port(MFC_CMD, Some(MFC_SPU_QUEUE_DEPTH), None),
        channel_port(MFC_WR_TAG_UPDATE, Some(1), None),
        channel_port(MFC_RD_TAG_STAT, Some(0), Some(Zero)),
        channel_port(MFC_RD_LIST_STALL_STAT, Some(0), Some(Zero)),
        channel_port(MFC_RD_ATOMIC_STAT, Some(0), ATOMIC),
        channel_port(SPU_WR_OUT_MBOX, Some(1), None),
        channel_port(SPU_RD_IN_MBOX, Some(0), Some(Zero)),
        channel_port(SPU_WR_OUT_INTR_MBOX, Some(1), None),
    ]
};

/// The row of `channel` in [`SPU_CHANNEL_PORTS`].
pub fn spu_channel_port(channel: u8) -> Option<&'static SpuChannelPort> {
    SPU_CHANNEL_PORTS.iter().find(|row| row.channel == channel)
}

/// `MFC_CNTL` Sc: a request to suspend both command queues (bit 63).
///
/// [CBEA p:229 s:15.10] Sc 0 requests normal queue operation, and 1 requests a suspend.
pub const MFC_CNTL_SC: u64 = 1;

/// `MFC_CNTL` Sm: a store with this bit set changes no Sc (bit 59).
///
/// [CBEA p:227 s:15.10] A store with Sm set leaves Sc as it was.
pub const MFC_CNTL_SM: u64 = 1 << (63 - 59);

/// `MFC_CNTL` Ss: both command queues are suspended (bits 54:55).
///
/// [CBEA p:229 s:15.10] Ss 00 is normal operation, and 11 is suspended.
pub const MFC_CNTL_SS: u64 = 0b11 << (63 - 55);

/// `MFC_CNTL` Q: both command queues are empty (bit 49).
///
/// [CBEA p:229 s:15.10] Q is 1 while the SPU queue and the proxy queue are both empty.
pub const MFC_CNTL_Q: u64 = 1 << (63 - 49);

/// `MFC_CNTL` Pc: a request to purge both command queues (bit 48).
///
/// [CBEA p:229 s:15.10] Pc 1 requests a purge.
pub const MFC_CNTL_PC: u64 = 1 << (63 - 48);

/// `MFC_CNTL` Ps: the purge of both command queues is complete (bits
/// 38:39).
///
/// [CBEA p:228 s:15.10] Ps 11 is a complete purge.
pub const MFC_CNTL_PS: u64 = 0b11 << (63 - 39);

/// `MFC_CNTL` R: a request to restart the command that a translation
/// fault stopped (bit 31).
///
/// [CBEA p:228 s:15.10] A store with R set reissues the command that waits on a translation fault.
pub const MFC_CNTL_R: u64 = 1 << (63 - 31);

/// `MFC_CNTL` Dh: a halt of the SPU decrementer (bit 28).
///
/// [CBEA p:228 s:15.10] Dh 1 halts the decrementer.
pub const MFC_CNTL_DH: u64 = 1 << (63 - 28);

/// The bits of `SPU_Cfg` that a load gives: its low word. The capture
/// `spu_raw_lifecycle` reads that word back as the two mode bits alone.
pub const SPU_CFG_READ_BITS: u64 = 0xFFFF_FFFF;

/// A kernel instruction that loads a register of an SPE's area and keeps
/// only some of its bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpuAreaReader {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The effective address of the load.
    pub reader: u64,
    /// The bits of the loaded register that the code after the load
    /// keeps.
    pub kept: u64,
}

/// One reader of the 4.93 kernel.
const fn reader(low: u64, kept: u64) -> SpuAreaReader {
    SpuAreaReader {
        firmware: "4.93",
        reader: 0x8000_0000_0000_0000 | low,
        kept,
    }
}

/// The loads of `SPU_Status`, `MFC_CNTL` and `SPU_Cfg` for which the kept
/// bits are known, ascending by address.
///
/// Other loads of the kernel keep the whole register: they store it, print
/// it, or return it. They have no row, and [`kept_bits`] takes a load with
/// no row as one that keeps every bit.
///
/// Facts: `topic:hw.spu.area_readers`.
pub const SPU_AREA_READERS: &[SpuAreaReader] = &[
    // The function that waits until the SPU stops with a given stop code bit.
    // [OFW-4.93 lv2_kernel a:0x8000000000036204-0x800000000003620C]
    reader(0x3_6204, SPU_STATUS_STOPPED | SPU_STATUS_CODE_BIT),
    // The function that suspends and purges the MFC queues.
    // [OFW-4.93 lv2_kernel a:0x800000000003660C-0x8000000000036614]
    reader(0x3_660C, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x8000000000036640-0x8000000000036648]
    reader(0x3_6640, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x800000000003667C-0x8000000000036688]
    reader(0x3_667C, MFC_CNTL_PS),
    // [OFW-4.93 lv2_kernel a:0x800000000003669C-0x80000000000366A4]
    reader(0x3_669C, MFC_CNTL_SS),
    // The function that stops the SPU.
    // [OFW-4.93 lv2_kernel a:0x8000000000036728-0x8000000000036730]
    reader(0x3_6728, SPU_STATUS_RUNNING),
    // [OFW-4.93 lv2_kernel a:0x8000000000036744-0x800000000003674C]
    reader(0x3_6744, SPU_STATUS_RUNNING),
    // [OFW-4.93 lv2_kernel a:0x8000000000036780-0x8000000000036788]
    reader(0x3_6780, SPU_STATUS_RUNNING),
    // The function that initializes the SPU.
    // [OFW-4.93 lv2_kernel a:0x8000000000036BD0-0x8000000000036BD8]
    reader(0x3_6BD0, SPU_STATUS_RUNNING),
    // [OFW-4.93 lv2_kernel a:0x8000000000036BEC-0x8000000000036BF4]
    reader(0x3_6BEC, SPU_STATUS_RUNNING),
    // [OFW-4.93 lv2_kernel a:0x8000000000036C28-0x8000000000036C30]
    reader(0x3_6C28, SPU_STATUS_RUNNING),
    // [OFW-4.93 lv2_kernel a:0x8000000000036C38-0x8000000000036C44]
    reader(0x3_6C38, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x8000000000036C70-0x8000000000036C78]
    reader(0x3_6C70, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x8000000000036CAC-0x8000000000036CB8]
    reader(0x3_6CAC, MFC_CNTL_PS),
    // [OFW-4.93 lv2_kernel a:0x8000000000036CCC-0x8000000000036CD4]
    reader(0x3_6CCC, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x8000000000036F1C-0x8000000000036F24]
    reader(0x3_6F1C, SPU_STATUS_RUNNING),
    // The function that resumes the MFC queues of a suspended SPU.
    // [OFW-4.93 lv2_kernel a:0x800000000003719C-0x80000000000371A0]
    reader(0x3_719C, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x80000000000371E0-0x80000000000371E4]
    reader(0x3_71E0, MFC_CNTL_SS),
    // The function that gives the configuration of a Raw SPU.
    // [OFW-4.93 lv2_kernel a:0x8000000000037204-0x800000000003720C]
    reader(0x3_7204, SPU_CFG_READ_BITS),
    // The function that stops the SPU with a bounded wait.
    // [OFW-4.93 lv2_kernel a:0x8000000000037428-0x800000000003742C]
    reader(0x3_7428, SPU_STATUS_RUNNING),
    // [OFW-4.93 lv2_kernel a:0x8000000000037444-0x8000000000037448]
    reader(0x3_7444, SPU_STATUS_RUNNING),
    // [OFW-4.93 lv2_kernel a:0x8000000000037480-0x8000000000037484]
    reader(0x3_7480, SPU_STATUS_RUNNING),
    // The function that resumes the MFC queues when they are suspended.
    // [OFW-4.93 lv2_kernel a:0x80000000000374B4-0x80000000000374B8]
    reader(0x3_74B4, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x80000000000374D0-0x80000000000374D4]
    reader(0x3_74D0, MFC_CNTL_SS),
    // The function that suspends the MFC queues alone.
    // [OFW-4.93 lv2_kernel a:0x80000000000378FC-0x8000000000037904]
    reader(0x3_78FC, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x8000000000037930-0x8000000000037938]
    reader(0x3_7930, MFC_CNTL_SS),
    // The suspend of the MFC queues that restarts a faulted command.
    // [OFW-4.93 lv2_kernel a:0x8000000000037E70-0x8000000000037E74]
    reader(0x3_7E70, MFC_CNTL_SS),
    // Two more functions that resume the MFC queues.
    // [OFW-4.93 lv2_kernel a:0x800000000003A61C-0x800000000003A620]
    reader(0x3_A61C, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x800000000003A640-0x800000000003A644]
    reader(0x3_A640, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x800000000003A660-0x800000000003A664]
    reader(0x3_A660, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x800000000003B24C-0x800000000003B250]
    reader(0x3_B24C, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x800000000003B270-0x800000000003B274]
    reader(0x3_B270, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x800000000003B290-0x800000000003B294]
    reader(0x3_B290, MFC_CNTL_SS),
    // The function that sets the channels and then resumes the MFC queues.
    // [OFW-4.93 lv2_kernel a:0x800000000004263C-0x8000000000042640]
    reader(0x4_263C, MFC_CNTL_SS),
    // The function that loads the decrementer with a small SPU program.
    // [OFW-4.93 lv2_kernel a:0x80000000000437B8-0x80000000000437C0]
    reader(0x4_37B8, SPU_STATUS_RUNNING),
    // The function that gives an SPU its saved MFC and run state.
    // [OFW-4.93 lv2_kernel a:0x8000000000043890-0x8000000000043894]
    reader(0x4_3890, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x8000000000043914-0x8000000000043918]
    reader(0x4_3914, MFC_CNTL_SS),
    // The function that stops the SPU and suspends its MFC for a save.
    // [OFW-4.93 lv2_kernel a:0x8000000000043990-0x8000000000043994]
    reader(0x4_3990, SPU_STATUS_RUNNING),
    // [OFW-4.93 lv2_kernel a:0x80000000000439A0-0x80000000000439A8]
    reader(0x4_39A0, SPU_STATUS_STOPPED),
    // [OFW-4.93 lv2_kernel a:0x8000000000043A04-0x8000000000043A08]
    reader(0x4_3A04, MFC_CNTL_SS),
    // The function that starts the SPU.
    // [OFW-4.93 lv2_kernel a:0x8000000000043CEC-0x8000000000043CF4]
    reader(0x4_3CEC, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x8000000000043D08-0x8000000000043D10]
    reader(0x4_3D08, MFC_CNTL_SS),
    // The function that loads the segments of an SPU program.
    // [OFW-4.93 lv2_kernel a:0x8000000000043D74-0x8000000000043D80]
    reader(0x4_3D74, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x8000000000043DE4-0x8000000000043DE8]
    reader(0x4_3DE4, MFC_CNTL_SS),
    // The function that loads registers 3 to 6 with a small SPU program.
    // [OFW-4.93 lv2_kernel a:0x80000000000441EC-0x80000000000441F0]
    reader(0x4_41EC, SPU_STATUS_RUNNING),
    // The function that restores an SPU with a small SPU program.
    // [OFW-4.93 lv2_kernel a:0x800000000004441C-0x8000000000044424]
    reader(0x4_441C, SPU_STATUS_RUNNING),
    // The function that stops the SPU and purges the MFC queues.
    // [OFW-4.93 lv2_kernel a:0x80000000000444D0-0x80000000000444D4]
    reader(0x4_44D0, SPU_STATUS_RUNNING),
    // [OFW-4.93 lv2_kernel a:0x80000000000444EC-0x800000000004450C]
    reader(0x4_44EC, SPU_STATUS_RUNNING),
    // [OFW-4.93 lv2_kernel a:0x80000000000444F8-0x800000000004450C]
    reader(0x4_44F8, SPU_STATUS_RUNNING),
    // [OFW-4.93 lv2_kernel a:0x8000000000044520-0x8000000000044524]
    reader(0x4_4520, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x8000000000044554-0x8000000000044558]
    reader(0x4_4554, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x8000000000044594-0x800000000004459C]
    reader(0x4_4594, MFC_CNTL_PS),
    // The function that saves an SPU with a small SPU program.
    // [OFW-4.93 lv2_kernel a:0x80000000000447B4-0x80000000000447BC]
    reader(0x4_47B4, SPU_STATUS_RUNNING),
    // The function that prepares the restore of an SPU.
    // [OFW-4.93 lv2_kernel a:0x80000000000448EC-0x80000000000448F8]
    reader(0x4_48EC, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x8000000000044938-0x800000000004493C]
    reader(0x4_4938, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x800000000004497C-0x8000000000044984]
    reader(0x4_497C, MFC_CNTL_PS),
    // [OFW-4.93 lv2_kernel a:0x800000000004499C-0x80000000000449A0]
    reader(0x4_499C, MFC_CNTL_SS),
    // The function that stores the saved registers of an SPU.
    // [OFW-4.93 lv2_kernel a:0x8000000000044C6C-0x8000000000044C70]
    reader(0x4_4C6C, MFC_CNTL_SS),
    // The two functions that save an SPU with an MFC proxy put.
    // [OFW-4.93 lv2_kernel a:0x8000000000045088-0x8000000000045090]
    reader(0x4_5088, MFC_CNTL_PS),
    // [OFW-4.93 lv2_kernel a:0x80000000000450B4-0x80000000000450B8]
    reader(0x4_50B4, MFC_CNTL_SS),
    // [OFW-4.93 lv2_kernel a:0x8000000000045304-0x800000000004530C]
    reader(0x4_5304, MFC_CNTL_PS),
    // [OFW-4.93 lv2_kernel a:0x8000000000045330-0x8000000000045334]
    reader(0x4_5330, MFC_CNTL_SS),
    // A second suspend of the MFC queues that restarts a faulted command.
    // [OFW-4.93 lv2_kernel a:0x800000000004595C-0x8000000000045960]
    reader(0x4_595C, MFC_CNTL_SS),
];

/// `SPU_Status` R as a bit of a loaded register.
const SPU_STATUS_RUNNING: u64 = super::spu::SPU_STATUS_R as u64;

/// `SPU_Status` P as a bit of a loaded register.
const SPU_STATUS_STOPPED: u64 = super::spu::SPU_STATUS_P as u64;

/// The bit of the stop code in `SPU_Status` that the kernel tests after a
/// stop, bit 3 of the word.
const SPU_STATUS_CODE_BIT: u64 = 1 << (31 - 3);

/// The bits that the load at `pc` of the kernel of `firmware` keeps of a
/// register of an SPE's area. A load with no row keeps every bit.
pub fn kept_bits(firmware: &str, pc: u64) -> u64 {
    SPU_AREA_READERS
        .iter()
        .find(|row| row.firmware == firmware && row.reader == pc)
        .map_or(u64::MAX, |row| row.kept)
}

#[cfg(test)]
#[path = "tests/spu_area_tests.rs"]
mod tests;
