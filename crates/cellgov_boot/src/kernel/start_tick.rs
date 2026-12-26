//! The guest tick at which a USB controller started, as two words of the
//! controller's register file. The controller's frame count reads the
//! ticks since then.

use cellgov_mem::{RegisterTick, RegisterWord};

/// The number of words that hold the tick of a start.
pub(super) const START_TICK_WORDS: usize = 2;

/// The words that hold `tick`: bits 63:32, then bits 31:0.
pub(super) fn start_tick_words(tick: RegisterTick) -> [RegisterWord; START_TICK_WORDS] {
    // Each half of the tick fills one word.
    [
        RegisterWord::known((tick.0 >> 32) as u32),
        RegisterWord::known(tick.0 as u32),
    ]
}

/// The ticks from the start that `started` holds to `tick`. The result is 0
/// for a thread whose clock is behind the start.
pub(super) fn ticks_since_start(
    started: [RegisterWord; START_TICK_WORDS],
    tick: RegisterTick,
) -> u64 {
    let [high, low] = started.map(|word| u64::from(word.value));
    tick.0.saturating_sub((high << 32) | low)
}
