//! A disk completion whose writes reach a word that a register file owns.

use super::*;
use crate::device_interrupt::fixture::paused;
use crate::{IrqStateBitmapKey, IrqStateBitmapRegistration};
use cellgov_mem::{DmaView, OwnedBytes, RegisterStore, RegisterWord};

#[test]
fn a_completion_write_that_a_register_file_cannot_settle_is_a_refusal() {
    const FILE: u64 = 0x240_0381_0010;
    const BITMAP: u64 = 0x1000;
    fn refuse_stores(_: &mut [RegisterWord], _: usize, _: RegisterStore, _: DmaView<'_>) -> bool {
        false
    }
    fn at_word(words: &[RegisterWord]) -> OwnedBytes {
        ByteRange::new(GuestAddr::new(u64::from(words[0].value)), 4)
            .map_or(OwnedBytes::Unnamed, OwnedBytes::Range)
    }
    let key = IrqStateBitmapKey {
        ppe_id: game_os_logical_ppe_id("4.93").expect("the 4.93 logical PPE id"),
        thread: 1,
    };
    let due = TICK + REQUEST_TIME.raw();
    let refused = Err(refusal(UNSETTLED));
    // Each row: a word that a register file owns, and whether the refusal
    // comes before the sectors land.
    for (owned, before_the_sectors) in [(BUFFER_ADDRESS + 0x1FC, true), (BITMAP, false)] {
        let mut hv = opened();
        let changes = [
            InterruptChange::BitmapRegistered(IrqStateBitmapRegistration {
                key,
                lpar_address: BITMAP,
            }),
            InterruptChange::PlugConnect(EventReceivePort {
                id: PORT,
                connection: Some(key),
                plug: 9,
            }),
            paused(),
        ];
        for change in changes {
            hv.apply_change_unchecked(change.into());
        }
        let mut memory = memory();
        let word = u32::try_from(owned).expect("a word");
        memory
            .declare_unmodelled(FILE - 0x10, 0x1000)
            .expect("span");
        memory
            .declare_registers(&[(FILE, RegisterWord::known(word))], refuse_stores)
            .expect("registers");
        memory.declare_register_owner(FILE, at_word).expect("owner");
        registers(read_at(&mut hv, TICK, &KERNEL_READ));
        let before = hv.groups().clone();
        let event = StorageCompletion {
            unit: UnitId::new(9),
            tick: GuestTicks::new(due),
        };
        let landing = hv.clone().due_sector_write(&event, &memory);
        assert_eq!(landing.is_err(), before_the_sectors, "{owned:#x}");
        assert_eq!(complete_in(&mut hv, due, &memory), refused, "{owned:#x}");
        assert_eq!(hv.groups(), &before, "{owned:#x}");
        assert_eq!(hv.refusal(), refused.clone().err(), "{owned:#x}");
    }
}
