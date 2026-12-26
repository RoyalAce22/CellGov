//! The events that a stopped SPU gets from another unit's channel store.

use cellgov_event::UnitId;
use cellgov_exec::ExecutionUnit;
use cellgov_ps3_abi::hw::spu::event::{MB, TM};
use cellgov_time::{tb_to_ticks, GuestTicks};

use crate::SpuExecutionUnit;

#[test]
fn a_raise_of_the_channel_events_leaves_the_decrementer_unsampled() {
    let mut unit = SpuExecutionUnit::new(UnitId::new(1));
    let state = unit.state_mut();
    state.channels.decrementer.write(0, 5);
    // The count passed zero at time base 6. No step looked at it since.
    state.set_clock(GuestTicks::new(tb_to_ticks(100, 1)));
    let before = state.channels.decrementer;

    unit.raise_channel_events(&[7]);
    let channels = &unit.state().channels;
    assert_eq!(channels.pending_events & (MB | TM), MB);
    assert_eq!(channels.decrementer, before);
    assert!(!channels.clock_read);

    // The next look of the SPU itself finds the crossing.
    unit.state_mut().update_events();
    assert_eq!(unit.state().channels.pending_events & (MB | TM), MB | TM);
}
