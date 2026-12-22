//! What instrumented code emits progress against.

/// Reports progress without access to the terminal.
///
/// Keep [`Self::advanced`] cheap enough for one call per piece in a write or step loop.
/// Phase codes index the label table in [`super::Task`].
pub trait ProgressSink: Sync {
    /// The work entered the phase at `code`.
    fn phase(&self, code: u8);
    /// Sets the denominator in the task's unit before the first advance.
    ///
    /// `items` counts the secondary unit, including items that may not finish.
    /// Omit this call if the denominator is unknown.
    fn totals(&self, items: usize, amount: u64);
    /// Work already done before this run started, for a resumed
    /// transfer; it counts toward the ratio but not the rate. Call
    /// before the first [`Self::advanced`].
    fn preset_done(&self, amount: u64);
    /// Work began on the item named `name`.
    fn item_started(&self, name: &str);
    /// Amount newly done since the last call, in the task's unit.
    fn advanced(&self, delta: u64);
    /// The current item finished.
    fn item_finished(&self);
    /// The work completed successfully.
    ///
    /// A live bar stops drawing within one render tick. Call [`super::ProgressBar::finish`] to join it.
    /// On an exit that skips destructors, call [`super::release_terminal`].
    fn finished(&self);
}

/// The no-op sink.
impl ProgressSink for () {
    fn phase(&self, _code: u8) {}
    fn totals(&self, _items: usize, _amount: u64) {}
    fn preset_done(&self, _amount: u64) {}
    fn item_started(&self, _name: &str) {}
    fn advanced(&self, _delta: u64) {}
    fn item_finished(&self) {}
    fn finished(&self) {}
}
