//! lv1's reset of a physical SPU that it takes back from a logical SPE.
//!
//! The destruct of an enabled SPE resets the SPU that the SPE held. This
//! module repeats the stores of that reset on the paths that land the
//! kernel's own stores. Of the boot reset's stores to the registers that
//! CellGov models, the take-back reset leaves out those to the query
//! registers and to the SLB. The enable of the next SPE resets the SLB.
//!
//! The reset stores nothing to these parts, so they keep their state:
//! - the local store;
//! - the SPU's registers, its FPSCR and its reservation;
//! - the status of the last stop in `SPU_Status`;
//! - the pending events and the signal words. The reset can add an event, for
//!   example when it takes the message of `SPU_Out_Intr_Mbox`
//!   [CBEA p:161 s:9.12.6];
//! - `MFC_DAR`, the last request of `MFC_MSSync`, `Prxy_QueryMask` and the
//!   parameters of the next proxy command;
//! - the last message that a load took from `SPU_Out_Intr_Mbox`. The reset
//!   itself takes a message that waits there.
//!
//! CellGov chose that the reset takes no guest time. It is complete at the
//! commit of the hypercall, and no source gives the time of the console.
//!
//! Facts: `topic:hw.spu.area_reset`.

use cellgov_exec::{ChannelPort, UnitStatus};
use cellgov_ps3_abi::hw::spu::{
    MFC_RD_LIST_STALL_STAT, SPU_LSLR_FULL, SPU_NPC_OFFSET, SPU_RUN_CNTL_OFFSET,
};
use cellgov_ps3_abi::hw::spu_area::{
    SpuChannelReset, MFC_CNTL_OFFSET, MFC_CNTL_PC, MFC_CNTL_R, MFC_CNTL_SC, SPU_CFG_OFFSET,
    SPU_CHANNEL_RESETS, SPU_CHNL_CNT_OFFSET, SPU_CHNL_DATA_OFFSET, SPU_CHNL_INDEX_OFFSET,
    SPU_LSLR_OFFSET, SPU_PRIV_CNTL_OFFSET,
};
use cellgov_ps3_abi::lv1::spe::{LOGICAL_SPE_PRIV2_OFFSET, LOGICAL_SPE_PROBLEM_OFFSET};

use super::spu_channels::OutboundMailbox;
use super::spu_commands::SpuMfcStop;
use super::Runtime;

impl Runtime {
    /// Resets the physical SPU `spu` as lv1 does when it takes the SPU back.
    ///
    /// The reset ends after the stop of the SPU in these cases:
    /// - The MFC of the SPU holds a command. The run then stops with
    ///   [`SpuMfcStop::TakenBack`].
    /// - The SPU reached an instruction that CellGov does not run. The area
    ///   then refuses each access. The privilege 1 registers, which are not in
    ///   the area, keep their words.
    ///
    /// lv1 stores to `MFC_CNTL` in the middle of the first channel list: the
    /// suspend and the purge before the count of `MFC_Cmd`, and the restart
    /// after it. No channel depends on that order.
    ///
    /// Facts: `hw.spu.area_reset.take_back`,
    /// `hw.spu.area_reset.take_back_channel_walks`,
    /// `hw.spu.area_reset.take_back_privileged_control`,
    /// `hw.spu.area_reset.take_back_storage_limit`.
    pub(super) fn reset_spu_area(&mut self, spu: u64) {
        let Some(unit) = self.spu_areas.0.get(&spu).map(|area| area.unit) else {
            return;
        };
        self.reset_problem_register(spu, SPU_RUN_CNTL_OFFSET);
        let area = self.spu_areas.0.get(&spu);
        if area.is_some_and(|area| !self.mfc_queue_empty(area)) {
            self.refuse_spu_mfc(spu, SpuMfcStop::TakenBack);
            return;
        }
        if self.registry.effective_status(unit) == Some(UnitStatus::Faulted) {
            return;
        }
        self.reset_problem_register(spu, SPU_NPC_OFFSET);
        self.reset_privilege_2_register(spu, SPU_CFG_OFFSET, 0);
        for value in [MFC_CNTL_SC, MFC_CNTL_PC, MFC_CNTL_R] {
            self.reset_privilege_2_register(spu, MFC_CNTL_OFFSET, value);
        }
        let [channels, mailboxes] = SPU_CHANNEL_RESETS;
        self.reset_spu_channels(spu, channels);
        let mailbox = OutboundMailbox::Interrupt;
        if self.spu_outbound_message(unit, mailbox).is_some() {
            self.take_spu_outbound_message(spu, mailbox);
        }
        self.reset_privilege_2_register(spu, SPU_PRIV_CNTL_OFFSET, 0);
        self.reset_privilege_2_register(spu, SPU_LSLR_OFFSET, u64::from(SPU_LSLR_FULL));
        self.reset_spu_channels(spu, mailboxes);
        self.reset_spu_privilege_1(spu);
        self.project_spu_area(spu);
    }

    /// Lands each store of `resets` to a channel of `spu`.
    fn reset_spu_channels(&mut self, spu: u64, resets: &[SpuChannelReset]) {
        for &reset in resets {
            let (channel, offset, value) = match reset {
                SpuChannelReset::Count { channel, count } => (channel, SPU_CHNL_CNT_OFFSET, count),
                SpuChannelReset::Data { channel } => (channel, SPU_CHNL_DATA_OFFSET, 0),
            };
            self.reset_privilege_2_register(spu, SPU_CHNL_INDEX_OFFSET, u64::from(channel));
            // The console keeps the count 1 of an unread stall status and
            // gives it the data 0. The SPU unit cannot hold the channel in
            // that state. So the status goes, and an access that depends on
            // the count stops by name.
            let unread = reset
                == SpuChannelReset::Data {
                    channel: MFC_RD_LIST_STALL_STAT,
                }
                && !self.spu_channel_counts_0(spu, channel);
            if unread {
                self.reset_privilege_2_register(spu, SPU_CHNL_CNT_OFFSET, 0);
            }
            self.reset_privilege_2_register(spu, offset, u64::from(value));
            let area = self.spu_areas.0.get(&spu);
            if let Some(unit) = area.filter(|_| unread).map(|area| area.unit) {
                if let Some(target) = self.registry.get_mut(unit) {
                    target.mark_channel_port(ChannelPort::Count(channel), false);
                }
            }
        }
    }

    /// Lands lv1's store of 0 to the problem state register at `offset`.
    fn reset_problem_register(&mut self, spu: u64, offset: u32) {
        let offset = LOGICAL_SPE_PROBLEM_OFFSET + u64::from(offset);
        self.land_spu_reset_store(spu, offset, &[0; 4]);
    }

    /// Lands lv1's store of `value` to the privilege 2 register at `offset`.
    fn reset_privilege_2_register(&mut self, spu: u64, offset: u64, value: u64) {
        let offset = LOGICAL_SPE_PRIV2_OFFSET + offset;
        self.land_spu_reset_store(spu, offset, &value.to_be_bytes());
    }

    /// Lands a store of the reset. The runtime logs a refusal as a broken
    /// invariant.
    fn land_spu_reset_store(&mut self, spu: u64, offset: u64, bytes: &[u8]) {
        if let Err(err) = self.land_spu_area_store(spu, offset, bytes) {
            self.lv2_host.log_invariant_break(
                "runtime.spu_area_reset_refused",
                format_args!("physical SPU {spu} refused lv1's store at 0x{offset:x}: {err}"),
            );
        }
    }
}
