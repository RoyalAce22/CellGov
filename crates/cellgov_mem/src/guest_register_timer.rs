//! The actions that a device ends at a guest time, with no store and no
//! load.
//!
//! The words of the register file hold the time of each end, so the content
//! hash covers them. The memory ends no action by itself: the runtime reads
//! the next time and calls [`GuestMemory::end_register_actions`] at it.

use super::{GuestMemory, MemError, RegisterTick, RegisterWord};

/// The callbacks that end the running actions of a register file's device.
///
/// `words` holds the same words as for
/// [`RegisterRule`](super::RegisterRule). The results must depend only on the
/// arguments.
#[derive(Debug, Clone, Copy)]
pub struct RegisterTimer {
    /// Gives the guest time at which the next action ends, or `None` while no
    /// action runs.
    pub next: fn(words: &[RegisterWord]) -> Option<RegisterTick>,
    /// Ends each action whose time is at or before `tick`. It must leave no
    /// such action, and must keep the bytes that the device owns.
    pub end: fn(words: &mut [RegisterWord], tick: RegisterTick),
}

impl GuestMemory {
    /// Give the register file that holds the word at `real` the timer
    /// `timer`.
    ///
    /// # Errors
    ///
    /// Declares nothing on an error. Returns [`MemError::NoRegisterWord`]
    /// when the memory holds no register word at `real`.
    pub fn declare_register_timer(
        &mut self,
        real: u64,
        timer: RegisterTimer,
    ) -> Result<(), MemError> {
        let (file, _) = self
            .register_at(real)
            .ok_or(MemError::NoRegisterWord { real })?;
        self.register_files[file].timer = Some(timer);
        Ok(())
    }

    /// The earliest guest time at which a device ends an action, or `None`
    /// while no action runs.
    pub fn next_register_action(&self) -> Option<RegisterTick> {
        self.register_files
            .iter()
            .filter_map(|file| (file.timer?.next)(&file.words))
            .min()
    }

    /// End each action of a device whose time is at or before `tick`.
    ///
    /// # Panics
    ///
    /// Panics in a debug build when a timer leaves an action that is due, or
    /// changes the bytes that its device owns.
    pub fn end_register_actions(&mut self, tick: RegisterTick) {
        let due = |next: Option<RegisterTick>| next.is_some_and(|at| at <= tick);
        for file in &mut self.register_files {
            let Some(timer) = file.timer.filter(|timer| due((timer.next)(&file.words))) else {
                continue;
            };
            let mut words = file.words.clone();
            (timer.end)(&mut words, tick);
            debug_assert!(
                !due((timer.next)(&words)),
                "a register timer left an action that is due at tick {}",
                tick.0
            );
            debug_assert!(
                file.keeps_owned(&file.words, &words)
                    && file.claimed(&file.words, &words).is_none(),
                "a register timer changed the bytes that its device owns"
            );
            file.set(words, self.register_tick);
            self.cached_hash.set(None);
        }
    }
}

#[cfg(test)]
#[path = "tests/register_timer_tests.rs"]
mod tests;
