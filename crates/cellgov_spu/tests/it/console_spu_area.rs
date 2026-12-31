//! The registers and the local store of a physical SPU's area read back as
//! the console's Raw SPU window does. The captures `spu_raw_lifecycle`,
//! `spu_raw_proxy_query`, `spu_raw_status`, `spu_raw_window_modes` and
//! `spu_in_mbox_overrun` give the words.

#![allow(
    clippy::unwrap_used,
    reason = "integration test: a panic on unexpected failure is the right behavior"
)]

use cellgov_core::Runtime;
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::UnitStatus;
use cellgov_ps3_abi::hw::spu::{
    SPU_IN_MBOX_DEPTH, SPU_RD_IN_MBOX, SPU_STATUS_R, SPU_WR_OUT_INTR_MBOX, SPU_WR_OUT_MBOX,
};
use cellgov_ps3_abi::hw::spu_privilege_1::INT_STAT_OFFSETS;
use cellgov_sync::MailboxId;

use crate::asm::{rdch, wrch};
use crate::console_raw_status;
use crate::spu_area::{
    commit, range, runtime, state, store, word, AREA, CONFIG, OUT_INTR_MBOX, OUT_MBOX, PRIVILEGE_1,
    PROBLEM,
};
use crate::support::words;

const QUEUE_STATUS: u64 = PROBLEM + 0x3104;
const QUERY_TYPE: u64 = PROBLEM + 0x3204;
const QUERY_MASK: u64 = PROBLEM + 0x321C;
const TAG_STATUS: u64 = PROBLEM + 0x322C;
const IN_MBOX: u64 = PROBLEM + 0x400C;
const MBOX_STAT: u64 = PROBLEM + 0x4014;
const RUN_CNTL: u64 = PROBLEM + 0x401C;
const STATUS: u64 = PROBLEM + 0x4024;
const NPC: u64 = PROBLEM + 0x4034;
const SIGNAL_1: u64 = PROBLEM + 0x1_400C;
const SIGNAL_2: u64 = PROBLEM + 0x1_C00C;

/// The word at `at` of the area, as a load gets it.
fn read(rt: &Runtime, at: u64) -> u32 {
    let bytes = rt.memory().read(range(at, 4)).unwrap();
    u32::from_be_bytes(bytes[..].try_into().unwrap())
}

#[test]
fn a_new_area_and_its_first_stores_read_back_as_the_raw_spu_window_does() {
    let console = words("spu_raw_lifecycle");
    let (mut rt, _) = runtime(vec![
        store(CONFIG, &3u64.to_be_bytes()),
        word(AREA + 0x3000, 0xCAFE_F00D),
        word(IN_MBOX, 0x41),
        // The kernel stores this mask when it prepares a Raw SPU.
        // Facts: `hw.spu.area_start.tag_poll`.
        word(QUERY_MASK, 1),
        word(QUERY_TYPE, 0),
    ]);
    assert_eq!(read(&rt, STATUS) & SPU_STATUS_R, console[38] & SPU_STATUS_R);
    assert_eq!(read(&rt, MBOX_STAT), console[39]);
    let proxy = words("spu_raw_proxy_query");
    assert_eq!(read(&rt, QUEUE_STATUS), proxy[2]);
    assert_eq!(read(&rt, QUERY_TYPE), proxy[3]);
    commit(&mut rt, 5);
    assert_eq!(read(&rt, QUERY_MASK), proxy[4]);
    assert_eq!(read(&rt, TAG_STATUS), proxy[5]);
    assert_eq!(read(&rt, QUERY_TYPE), proxy[6]);
    // The low word of SPU_Cfg, which the configuration call gives.
    assert_eq!(read(&rt, CONFIG + 4), console[33]);
    assert_eq!(read(&rt, AREA + 0x3000), console[40]);
    assert_eq!(read(&rt, MBOX_STAT), console[41]);
}

#[test]
fn a_program_started_in_the_area_stops_with_the_raw_spus_status_and_interrupts() {
    // The runtime sets the interrupt status of an area's SPU, and LV2 sets
    // that of a Raw SPU, so the capture holds each of them on its own.
    let (status, npc, [class_0, _, class_2]) = console_raw_status::console();
    let program = console_raw_status::PROGRAM;
    let at = (AREA..).step_by(4);
    let mut effects: Vec<_> = at.zip(program).map(|(at, insn)| word(at, insn)).collect();
    effects.extend([word(NPC, 0), word(RUN_CNTL, 1)]);
    let count = effects.len();
    let (mut rt, spu) = runtime(effects);
    commit(&mut rt, count);
    // One step for each word of the program is more than the stop needs.
    for _ in program {
        if rt.registry().effective_status(spu) == Some(UnitStatus::Runnable) {
            commit(&mut rt, 1);
        }
    }
    assert_eq!((read(&rt, STATUS), read(&rt, NPC)), (status, npc));
    // The probe's read of class 1 was refused, so the capture has no word of it.
    for (class, console) in [(0, class_0), (2, class_2)] {
        let register = PRIVILEGE_1 + INT_STAT_OFFSETS[class];
        let latched = u64::from(read(&rt, register)) << 32 | u64::from(read(&rt, register + 4));
        assert_eq!(latched, console, "class {class}");
    }
}

#[test]
fn the_outbound_mailboxes_give_the_raw_spus_counts_messages_and_interrupt() {
    let console = words("spu_raw_lifecycle");
    // The probe's program, with `ai r3, r3, 1` [SPU-ISA p:61 s:5] and
    // `il r4, 0x1EEF` [SPU-ISA p:52 s:4].
    let program = [
        rdch(3, SPU_RD_IN_MBOX),
        0x1C << 24 | 1 << 14 | 3 << 7 | 3,
        wrch(SPU_WR_OUT_MBOX, 3),
        0x081 << 23 | 0x1EEF << 7 | 4,
        wrch(SPU_WR_OUT_INTR_MBOX, 4),
        0x100,
    ];
    let at = (AREA..).step_by(4);
    let mut effects: Vec<_> = at.zip(program).map(|(at, insn)| word(at, insn)).collect();
    effects.extend([word(IN_MBOX, 0x41), word(NPC, 0), word(RUN_CNTL, 1)]);
    let count = effects.len();
    let loads = [(OUT_MBOX, 4), (OUT_INTR_MBOX, 8), (OUT_INTR_MBOX, 8)];
    let load = |(at, len)| Effect::SharedReadIntent {
        range: range(at, len),
        source: UnitId::new(0),
    };
    effects.extend(loads.map(load));
    let (mut rt, spu) = runtime(effects);
    commit(&mut rt, count);
    rt.set_unit_status_override(UnitId::new(0), UnitStatus::Blocked);
    for _ in program {
        if rt.registry().effective_status(spu) == Some(UnitStatus::Runnable) {
            commit(&mut rt, 1);
        }
    }
    rt.clear_unit_status_override(UnitId::new(0));

    let class_2 = PRIVILEGE_1 + INT_STAT_OFFSETS[2] + 4;
    assert_eq!(read(&rt, STATUS), console[43]);
    assert_eq!(read(&rt, MBOX_STAT), console[45]);
    assert_eq!(read(&rt, class_2), console[49]);
    assert_eq!(read(&rt, OUT_MBOX), console[46]);
    commit(&mut rt, 1);
    assert_eq!(read(&rt, MBOX_STAT), console[47]);
    assert_eq!(read(&rt, OUT_INTR_MBOX + 4), console[51]);
    commit(&mut rt, 1);
    assert_eq!(read(&rt, MBOX_STAT), console[52]);
    assert_eq!(read(&rt, class_2), console[53]);
    // The probe reads the empty interrupt mailbox again.
    // Facts: `lv2.raw_spu.puint_empty_read`.
    commit(&mut rt, 1);
    assert_eq!(read(&rt, OUT_INTR_MBOX + 4), console[60]);
    assert_eq!(read(&rt, MBOX_STAT), console[52]);
}

#[test]
fn signal_stores_combine_as_the_consoles_configuration_1_does() {
    let console = words("spu_raw_window_modes");
    let effects = vec![
        store(CONFIG, &1u64.to_be_bytes()),
        word(SIGNAL_1, 0x1),
        word(SIGNAL_1, 0x2),
        word(SIGNAL_2, 0x10),
        word(SIGNAL_2, 0x20),
    ];
    let count = effects.len();
    let (mut rt, spu) = runtime(effects);
    commit(&mut rt, count);
    assert_eq!(read(&rt, CONFIG + 4), console[7]);
    // The probe's SPU reads each channel once after the stores.
    let signals = &state(&rt, spu).signals;
    assert_eq!(
        [signals[0].word, signals[1].word],
        [console[21], console[22]]
    );
}

#[test]
fn a_store_to_a_full_inbound_mailbox_replaces_the_newest_message_as_on_the_console() {
    let path = cellgov_micro_suite::required_capture!("spu_in_mbox_overrun", "observation.json");
    let console = cellgov_compare::baseline::load(&path).unwrap();
    let [counts, messages] = &console.memory_regions[..] else {
        panic!("{} regions", console.memory_regions.len());
    };
    let words = |bytes: &[u8]| -> Vec<u32> {
        let words = bytes.as_chunks::<4>().0.iter();
        words.map(|&w| u32::from_be_bytes(w)).collect()
    };
    let queued = words(&counts.data)[1];
    let sent = [0x11, 0x22, 0x33, 0x44, 0x55];
    let (mut rt, spu) = runtime(sent.map(|message| word(IN_MBOX, message)).into());
    commit(&mut rt, sent.len());
    let mailbox = rt.mailbox_registry().get(MailboxId::new(spu.raw()));
    let held: Vec<u32> = mailbox.unwrap().iter().copied().collect();
    assert_eq!(held, words(&messages.data));
    assert_eq!(read(&rt, MBOX_STAT), (SPU_IN_MBOX_DEPTH - queued) << 8);
}
