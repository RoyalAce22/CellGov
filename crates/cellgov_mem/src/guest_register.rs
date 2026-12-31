//! The loader declares register files for devices whose memory spans are otherwise unmodelled.
//! A register word answers a load only for a declared reader, and only while the bits that the
//! reader keeps are known. Every other load of a register word stops at the span.
//!
//! An execution unit asks [`GuestMemory::register_store_accepted`] before it stages a store, and
//! stops at the span when the answer is `false`. Only the staging drain applies the store.
//! [`GuestMemory::apply_commit`] refuses a register word.

use std::collections::BTreeMap;

use super::{DmaView, DmaWindow, DmaWindowChange, GuestMemory, MemError};
use crate::range::ByteRange;
use crate::staging::StagedWrite;

#[path = "guest_register_timer.rs"]
mod timer;
pub use timer::RegisterTimer;

/// The state of one register word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegisterWord {
    /// The word. Each bit outside `known` is 0.
    pub value: u32,
    /// The bits of the word that are known.
    pub known: u32,
}

impl RegisterWord {
    /// A word of which no bit is known.
    pub const UNKNOWN: Self = Self { value: 0, known: 0 };

    /// A word of which every bit is known.
    pub const fn known(value: u32) -> Self {
        Self {
            value,
            known: u32::MAX,
        }
    }
}

/// A store of a whole word to a register.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegisterStore {
    /// The stored word.
    pub value: u32,
    /// The bits of the stored word that the code of the store sets itself.
    ///
    /// A bit is the code's own when one of these holds:
    /// - the bit is known;
    /// - the bit is 1, because an unknown bit reads as 0;
    /// - no declared reader of the word stores the bit back unchanged
    ///   without keeping it. A reader that keeps the bit reads the word
    ///   only while the bit is known.
    ///
    /// The store of an overwriter can set an unknown 0 bit itself that is
    /// not in `own`, because a reader's store passes that bit back
    /// ([`GuestMemory::declare_register_overwriter`]).
    pub own: u32,
}

/// The store of a reader's code that writes the loaded word back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegisterPassBack {
    /// The effective address of the store instruction.
    pub store: u64,
    /// The bits of the loaded word that the store writes back unchanged.
    pub bits: u32,
}

/// Callback that applies a store to a register file.
///
/// The rule applies `store` to the word at `index`.
/// The slice contains the declared words in declaration order, then the
/// record words. Return `false` to refuse a store. The slice is a copy, which the memory keeps only
/// when the rule returns `true`.
///
/// The DMA view includes the earlier writes of the batch and their window
/// generations. The result must depend only on the arguments.
///
/// [`DmaView::tick`] gives the guest time of the store. The changed words
/// can depend on it, but the returned `bool` must not. When an execution
/// unit asks whether the rule accepts a store, the time is the start of its
/// step. When the commit applies the store, the time is the end of that
/// step.
pub type RegisterRule =
    fn(words: &mut [RegisterWord], index: usize, store: RegisterStore, dma: DmaView<'_>) -> bool;

/// A guest time in guest ticks, as the runtime gives it to the memory
/// ([`GuestMemory::set_register_tick`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct RegisterTick(pub u64);

/// Callback that counts the register word that a running device moves with
/// guest time.
///
/// `words` holds the same words as for [`RegisterRule`]. The result is the
/// index of the moving word and its value at `tick`, or `None` while no
/// word moves. The result must depend only on the arguments. Only the
/// value can depend on `tick`: `words` alone must decide whether a word
/// moves, and which one. Otherwise a load can get the value of an earlier
/// tick.
///
/// The count changes no word of the file, so the content hash does not
/// change as guest time passes. The [`RegisterRule`] keeps the state that
/// the count needs in the words, such as the tick at which the device
/// started.
pub type RegisterClock = fn(words: &[RegisterWord], tick: RegisterTick) -> Option<(usize, u32)>;

/// A change that ends the generation of a DMA window, as the expiry of a
/// register file gets it.
#[derive(Debug, Clone, Copy)]
pub struct RegisterChange<'a> {
    /// Each generation that the change ended.
    pub ended: &'a [u64],
    /// The real addresses of each write of the change.
    pub written: &'a [ByteRange],
    /// The bus id and the device id of each device whose DMA windows the
    /// hypervisor changed.
    pub remapped: &'a [(u64, u64)],
}

/// Callback that updates a register file when a change invalidates its record.
///
/// The slice contains the same words as for [`RegisterRule`].
/// Change the words only when the record depends on one of these:
///
/// - a DMA window generation in `ended`
/// - a byte in `written`
/// - a window of a device in `remapped`
///
/// Return `false` if the device could act on the invalid record before
/// another load or store reaches its registers.
/// The result must depend only on the arguments.
pub type RegisterExpiry = fn(words: &mut [RegisterWord], change: &RegisterChange<'_>) -> bool;

/// The state of a device's line that its register words give.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    /// The words make the line low.
    Low,
    /// The words make the line high.
    High,
    /// The known bits of the words do not settle the line.
    Unknown,
}

/// The line of a register file, which gives the state of the device's
/// line from its words.
///
/// `words` holds the words of the file, then its record words, as the
/// rule gets them. The memory reads the line from the words that the
/// last commit installed. The result must depend only on `words`.
pub type RegisterLine = fn(words: &[RegisterWord]) -> Line;

/// Callback that identifies the guest bytes a device can write on its own.
///
/// The slice contains the same words as for [`RegisterRule`].
/// For staged writes, the words include changes from earlier writes in
/// the batch. Checked reads, staged writes, and host writes that touch
/// owned bytes return [`MemError::OwnedByDevice`].
/// The result must depend only on `words`.
///
/// Memory refuses changes that give [`OwnedBytes::Unnamed`].
/// A nonempty range stays owned at the same address until memory resets.
/// A new claim counts as a write for other files' [`RegisterExpiry`] callbacks.
pub type RegisterOwned = fn(words: &[RegisterWord]) -> OwnedBytes;

/// The bytes of guest memory that the words of a register file give to
/// the device ([`RegisterOwned`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnedBytes {
    /// The device owns no byte.
    Nothing,
    /// The device owns the bytes at these real addresses.
    Range(ByteRange),
    /// The device can own bytes that the words do not name.
    Unnamed,
}

/// The words of each register file after a change, as the check of the
/// change computes them. The apply of the change installs them.
#[derive(Debug)]
#[must_use = "the apply installs the settled words"]
pub(crate) struct RegisterSettlement {
    /// For each register file, its words after the change, or `None` when
    /// the change keeps them.
    words: Vec<Option<Vec<RegisterWord>>>,
}

/// Whether each register file settles a direct change of the memory.
#[derive(Debug)]
#[must_use = "the apply installs the settled words or refuses the change"]
pub(crate) enum ChangeSettlement {
    /// Each file settles the change, and these are its words after it.
    Settled(RegisterSettlement),
    /// The file whose first word is at `real` cannot settle the change.
    Unsettled {
        /// The real address of the first word of the file.
        real: u64,
    },
}

/// The words of one device that one rule changes.
#[derive(Debug, Clone)]
pub(crate) struct RegisterFile {
    /// The real address of each word, in the order of the declaration.
    reals: Vec<u64>,
    /// The state of each word, then the record words. No address holds a
    /// record word, so only the rule reads and changes it.
    words: Vec<RegisterWord>,
    /// The value of each word, big-endian, for the views of loads. The
    /// word that `clock` counts has its value at the memory's tick.
    bytes: Vec<[u8; 4]>,
    /// For each word, the unknown bits that a declared reader can store
    /// back unchanged.
    passed: Vec<u32>,
    /// The state of each word at the declaration.
    initial: Vec<RegisterWord>,
    rule: RegisterRule,
    expiry: Option<RegisterExpiry>,
    line: Option<RegisterLine>,
    owned: Option<RegisterOwned>,
    clock: Option<RegisterClock>,
    timer: Option<RegisterTimer>,
}

impl RegisterFile {
    /// Install `words`, and count the moving word at `tick`.
    fn set(&mut self, words: Vec<RegisterWord>, tick: RegisterTick) {
        self.bytes = words.iter().map(|w| w.value.to_be_bytes()).collect();
        self.words = words;
        self.count(tick);
    }

    /// Give the views of loads the value that the moving word has at
    /// `tick`. Each unknown bit of the word stays 0.
    fn count(&mut self, tick: RegisterTick) {
        let moved = self.clock.and_then(|clock| clock(&self.words, tick));
        let Some((index, value)) = moved else {
            return;
        };
        if let (Some(bytes), Some(word)) = (self.bytes.get_mut(index), self.words.get(index)) {
            *bytes = (value & word.known).to_be_bytes();
        }
    }

    /// The store of `value` to the word at `index` of `words`, as the rule
    /// gets it.
    fn store(&self, words: &[RegisterWord], index: usize, value: u32) -> RegisterStore {
        let word = words[index];
        let unknown_zeros = !word.known & !value;
        RegisterStore {
            value,
            own: !(unknown_zeros & self.passed[index]),
        }
    }

    /// The words after a store of `value` to the word at `index` of
    /// `words`, or `None` when the rule refuses the store.
    fn after_store(
        &self,
        mut words: Vec<RegisterWord>,
        index: usize,
        value: u32,
        dma: DmaView<'_>,
    ) -> Option<Vec<RegisterWord>> {
        let before = words.clone();
        let store = self.store(&words, index, value);
        let accepted = (self.rule)(&mut words, index, store, dma);
        (accepted && self.keeps_owned(&before, &words)).then_some(words)
    }

    /// Whether `after` keeps the bytes that the owner gives for `before`.
    ///
    /// The result is `false` when one of these holds:
    /// - the owner gives [`OwnedBytes::Unnamed`] for `after`;
    /// - the owner names a range of one or more bytes for `before`, and
    ///   gives anything else for `after`.
    ///
    /// A file with no owner keeps its bytes. An empty range names no owned
    /// byte, as [`GuestMemory::owned_in`] reads it, so a change can release
    /// or move it.
    fn keeps_owned(&self, before: &[RegisterWord], after: &[RegisterWord]) -> bool {
        let Some(owned) = self.owned else {
            return true;
        };
        match (owned(before), owned(after)) {
            (_, OwnedBytes::Unnamed) => false,
            (OwnedBytes::Range(range), after) if !range.is_empty() => {
                after == OwnedBytes::Range(range)
            }
            _ => true,
        }
    }

    /// The range of one or more bytes that the owner names for `after`
    /// and not for `before`, or `None` when the change claims no byte.
    fn claimed(&self, before: &[RegisterWord], after: &[RegisterWord]) -> Option<ByteRange> {
        let owned = self.owned?;
        match owned(after) {
            OwnedBytes::Range(range)
                if !range.is_empty() && owned(before) != OwnedBytes::Range(range) =>
            {
                Some(range)
            }
            _ => None,
        }
    }

    /// The words after the expiry of `change`, and whether the file
    /// settles it. A file with no expiry keeps its words and settles, and
    /// so does each file for a change that ends no generation.
    fn expired(
        &self,
        mut words: Vec<RegisterWord>,
        change: &RegisterChange<'_>,
    ) -> (Vec<RegisterWord>, bool) {
        let settled = match self.expiry {
            Some(expiry) if !change.ended.is_empty() => {
                let before = words.clone();
                expiry(&mut words, change) && self.keeps_owned(&before, &words)
            }
            _ => true,
        };
        (words, settled)
    }
}

/// An instruction that a register word answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RegisterReader {
    /// The real address of the word.
    real: u64,
    /// The effective address of the instruction.
    reader: u64,
    /// The bits that must be known for the word to answer the load.
    kept: u32,
    /// The store that writes the loaded word back, with the bits it can
    /// pass back unknown.
    pass_back: Option<RegisterPassBack>,
    /// The gate of the load ([`GuestMemory::declare_register_reader_gated`]).
    gate: Option<ReaderGate>,
}

/// The register word that decides which gated bits a reader keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ReaderGate {
    /// The real address of the gate word.
    word: u64,
    /// The bits that the reader keeps while the same bit of the gate word
    /// is not a known 0.
    bits: u32,
}

/// A store instruction that a register word takes a store from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct RegisterWriter {
    /// The real address of the word.
    real: u64,
    /// The effective address of the store instruction.
    store: u64,
    /// The bits that the store sets itself and that the commit gives the
    /// rule as passed back ([`GuestMemory::declare_register_overwriter`]).
    overwrites: u32,
}

impl GuestMemory {
    /// Declare `words`, each at its real address, as one register file
    /// whose stores `rule` applies.
    ///
    /// # Errors
    ///
    /// Declares nothing on an error. For the first word that the memory
    /// refuses, returns the first of these that holds:
    /// - [`MemError::RegisterWordUnheld`] when its address is not a
    ///   multiple of 4, or when one unmodelled span does not hold all 4
    ///   bytes of it;
    /// - [`MemError::RegisterWordRepeated`] when an earlier entry of
    ///   `words` has its address, or when the memory holds a register word
    ///   at its address already;
    /// - [`MemError::RegisterWordSourced`] when the memory holds a sourced
    ///   word at its address;
    /// - [`MemError::RegisterValueOutsideKnown`] when its value has a bit
    ///   outside its known bits.
    pub fn declare_registers(
        &mut self,
        words: &[(u64, RegisterWord)],
        rule: RegisterRule,
    ) -> Result<(), MemError> {
        self.declare_registers_with_record(words, 0, rule, None)
    }

    /// Declare `words` as [`Self::declare_registers`] does, and give the
    /// file `record` record words after them.
    ///
    /// A record word starts with no known bit. The rule gets the record
    /// words after the declared words, and keeps in them what it must
    /// remember between stores. The content hash covers them. When a
    /// change ends the generation of a DMA window, the memory runs
    /// `expiry` over the words ([`RegisterExpiry`]).
    ///
    /// # Errors
    ///
    /// As [`Self::declare_registers`].
    pub fn declare_registers_with_record(
        &mut self,
        words: &[(u64, RegisterWord)],
        record: usize,
        rule: RegisterRule,
        expiry: Option<RegisterExpiry>,
    ) -> Result<(), MemError> {
        self.declare_register_file(words, record, rule, expiry, None)
    }

    /// Declare `words` as [`Self::declare_registers_with_record`] does,
    /// and give the file `line` ([`RegisterLine`]).
    ///
    /// [`Self::register_lines`] reports the line with the file's lowest
    /// word. A file with no line reports nothing.
    ///
    /// # Errors
    ///
    /// Declares nothing on an error, and returns one of these:
    /// - [`MemError::RegisterLineWithoutWords`] when `words` is empty, so
    ///   no lowest word names the line;
    /// - otherwise, as [`Self::declare_registers`].
    pub fn declare_registers_with_line(
        &mut self,
        words: &[(u64, RegisterWord)],
        record: usize,
        rule: RegisterRule,
        expiry: Option<RegisterExpiry>,
        line: RegisterLine,
    ) -> Result<(), MemError> {
        if words.is_empty() {
            return Err(MemError::RegisterLineWithoutWords);
        }
        self.declare_register_file(words, record, rule, expiry, Some(line))
    }

    /// The state of the line of each register file that has one, with the
    /// real address of the file's lowest word, in the order of that
    /// address.
    ///
    /// Each line comes from the words that the last commit installed.
    pub fn register_lines(&self) -> Vec<(u64, Line)> {
        let mut lines: Vec<(u64, Line)> = self
            .register_files
            .iter()
            .filter_map(|file| {
                let line = file.line?;
                let base = file.reals.iter().copied().min()?;
                Some((base, line(&file.words)))
            })
            .collect();
        lines.sort_by_key(|&(base, _)| base);
        lines
    }

    /// Declare a register file as [`Self::declare_registers_with_line`]
    /// does, with `line` when it is `Some`.
    fn declare_register_file(
        &mut self,
        words: &[(u64, RegisterWord)],
        record: usize,
        rule: RegisterRule,
        expiry: Option<RegisterExpiry>,
        line: Option<RegisterLine>,
    ) -> Result<(), MemError> {
        for (i, &(real, word)) in words.iter().enumerate() {
            let held = real.is_multiple_of(4)
                && self.unmodelled_spans.iter().any(|&(lo, hi)| {
                    lo <= real && real.checked_add(4).is_some_and(|end| end <= hi)
                });
            if !held {
                return Err(MemError::RegisterWordUnheld { real });
            }
            let repeated = words[..i].iter().any(|&(r, _)| r == real);
            if repeated || self.register_at(real).is_some() {
                return Err(MemError::RegisterWordRepeated { real });
            }
            if self.holds_sourced_word(real) {
                return Err(MemError::RegisterWordSourced { real });
            }
            if word.value & !word.known != 0 {
                return Err(MemError::RegisterValueOutsideKnown { real });
            }
        }
        let states: Vec<RegisterWord> = words
            .iter()
            .map(|&(_, w)| w)
            .chain(std::iter::repeat_n(RegisterWord::UNKNOWN, record))
            .collect();
        let mut file = RegisterFile {
            reals: words.iter().map(|&(r, _)| r).collect(),
            words: Vec::new(),
            bytes: Vec::new(),
            passed: vec![0; states.len()],
            initial: states.clone(),
            rule,
            expiry,
            line,
            owned: None,
            clock: None,
            timer: None,
        };
        file.set(states, self.register_tick);
        self.register_files.push(file);
        self.cached_hash.set(None);
        Ok(())
    }

    /// Give the register file that holds the word at `real` the owner
    /// `owned` ([`RegisterOwned`]).
    ///
    /// # Errors
    ///
    /// Declares nothing on an error. Returns the first of these that holds:
    /// - [`MemError::NoRegisterWord`] when the memory holds no register
    ///   word at `real`;
    /// - [`MemError::RegisterOwnerUnnamed`] when `owned` gives
    ///   [`OwnedBytes::Unnamed`] for the words of the file, or for its words
    ///   at the declaration, which a reset of the whole memory installs.
    pub fn declare_register_owner(
        &mut self,
        real: u64,
        owned: RegisterOwned,
    ) -> Result<(), MemError> {
        let (file, _) = self
            .register_at(real)
            .ok_or(MemError::NoRegisterWord { real })?;
        let file = &mut self.register_files[file];
        if owned(&file.words) == OwnedBytes::Unnamed || owned(&file.initial) == OwnedBytes::Unnamed
        {
            let real = file.reals.first().copied().unwrap_or(real);
            return Err(MemError::RegisterOwnerUnnamed { real });
        }
        file.owned = Some(owned);
        self.refresh_owned();
        Ok(())
    }

    /// Give the register file that holds the word at `real` the clock
    /// `clock` ([`RegisterClock`]).
    ///
    /// # Errors
    ///
    /// Declares nothing on an error. Returns [`MemError::NoRegisterWord`]
    /// when the memory holds no register word at `real`.
    pub fn declare_register_clock(
        &mut self,
        real: u64,
        clock: RegisterClock,
    ) -> Result<(), MemError> {
        let (file, _) = self
            .register_at(real)
            .ok_or(MemError::NoRegisterWord { real })?;
        let file = &mut self.register_files[file];
        file.clock = Some(clock);
        file.count(self.register_tick);
        Ok(())
    }

    /// Whether a register file of the memory has a clock
    /// ([`Self::declare_register_clock`]) or a timer
    /// ([`Self::declare_register_timer`]). Each needs the guest time.
    pub fn has_register_clock(&self) -> bool {
        let timed = |file: &RegisterFile| file.clock.is_some() || file.timer.is_some();
        self.register_files.iter().any(timed)
    }

    /// Move the memory to the guest time `tick`.
    ///
    /// Until the next call, each load of a moving word gets the value that
    /// the word has at `tick`, and each [`RegisterRule`] gets `tick` as the
    /// time of its store. The caller must set the tick before each step of
    /// an execution unit and before each commit. A later call can give an
    /// earlier tick, because two units run on clocks of their own.
    pub fn set_register_tick(&mut self, tick: RegisterTick) {
        self.register_tick = tick;
        for file in &mut self.register_files {
            file.count(tick);
        }
    }

    /// Compute the owned ranges again from the words of each register file
    /// that has an owner.
    fn refresh_owned(&mut self) {
        self.owned_ranges = self.owned_ranges_of(&[]);
    }

    /// The owned ranges, sorted, as `(start, stop, first word)`. The words
    /// of file `f` are `shadow[f]` when it is `Some`, and its installed
    /// words otherwise.
    fn owned_ranges_of(&self, shadow: &[Option<Vec<RegisterWord>>]) -> Vec<(u64, u64, u64)> {
        let mut owned: Vec<(u64, u64, u64)> = self
            .register_files
            .iter()
            .enumerate()
            .filter_map(|(f, file)| {
                let words = shadow
                    .get(f)
                    .and_then(Option::as_deref)
                    .unwrap_or(&file.words);
                // An empty range names no owned byte. The memory refuses
                // unnamed bytes at the declaration and at each change, so
                // no installed or settled words give them.
                let OwnedBytes::Range(range) = (file.owned?)(words) else {
                    return None;
                };
                if range.is_empty() {
                    return None;
                }
                let start = range.start().raw();
                let first = file.reals.first().copied().unwrap_or_default();
                Some((start, start.saturating_add(range.length()), first))
            })
            .collect();
        owned.sort_unstable();
        owned
    }

    /// The first byte of `[addr, addr + length)` that a device owns, with
    /// the real address of the first word of the owner's register file, or
    /// `None` when no device owns a byte of the range.
    pub fn owned_in(&self, addr: u64, length: u64) -> Option<(u64, u64)> {
        first_owned(&self.owned_ranges, addr, length)
    }

    /// The real address of the first word of each register file that owns
    /// the byte at `byte`, in ascending order.
    ///
    /// The list is empty when no device owns the byte. It holds more than
    /// one address when the owned ranges of two register files overlap.
    pub fn owners_of(&self, byte: u64) -> Vec<u64> {
        let mut owners: Vec<u64> = self
            .owned_ranges
            .iter()
            .filter(|&&(start, stop, _)| start <= byte && byte < stop)
            .map(|&(_, _, owner)| owner)
            .collect();
        owners.sort_unstable();
        owners
    }

    /// The number of register files that own the byte at `byte`, which is
    /// the length of [`Self::owners_of`] without the list.
    pub fn owner_count(&self, byte: u64) -> u32 {
        count_owners(&self.owned_ranges, byte)
    }

    /// [`MemError::OwnedByDevice`] for the first byte of
    /// `[addr, addr + length)` that a device owns, or `None` when no
    /// device owns a byte of the range.
    pub(crate) fn owned_error(&self, addr: u64, length: u64) -> Option<MemError> {
        owned_error_in(&self.owned_ranges, addr, length)
    }

    /// [`MemError::OwnedByDevice`] for the first byte of
    /// `[addr, addr + length)` that a device owns after the earlier writes
    /// of a batch, or `None` when no device owns a byte of the range.
    ///
    /// The owner of file `f` reads `shadow[f]` when the batch changed the
    /// words of the file, so a register store of the batch that names a
    /// range refuses each later write of the batch into it.
    fn batch_owned_error(
        &self,
        shadow: &[Option<Vec<RegisterWord>>],
        addr: u64,
        length: u64,
    ) -> Option<MemError> {
        let changed = self
            .register_files
            .iter()
            .zip(shadow)
            .any(|(file, words)| file.owned.is_some() && words.is_some());
        if !changed {
            return self.owned_error(addr, length);
        }
        owned_error_in(&self.owned_ranges_of(shadow), addr, length)
    }

    /// Declare the instruction at the effective address `reader` a reader
    /// of the register word at `real`.
    ///
    /// The word answers the reader's load while the bits of `kept` are
    /// known. `pass_back` names the store of the reader's code that writes
    /// the loaded word back, and the bits that it writes back unchanged.
    ///
    /// # Errors
    ///
    /// Declares nothing on an error. Returns one of these:
    /// - [`MemError::NoRegisterWord`] when the memory holds no register
    ///   word at `real`;
    /// - [`MemError::RegisterReaderRepeated`] when `reader` is a reader of
    ///   the word already.
    pub fn declare_register_reader(
        &mut self,
        real: u64,
        reader: u64,
        kept: u32,
        pass_back: Option<RegisterPassBack>,
    ) -> Result<(), MemError> {
        self.insert_register_reader(real, reader, kept, pass_back, None)
    }

    /// Declare the instruction at `reader` a reader of the register word at
    /// `real`, as [`Self::declare_register_reader`] does, with a gate.
    ///
    /// `gate` holds the real address of the gate word and the gated bits.
    /// The word answers the load while these bits are known:
    /// - each bit of `kept`;
    /// - each gated bit that is not a known 0 in the gate word.
    ///
    /// The memory reads the gate word at the load. The caller must make sure
    /// that no store sets a gated bit of the gate word between the load and
    /// the code's use of the loaded word. `pass_back` keeps its gated bits:
    /// while the gate bit is a known 0, the load can read a gated bit as a
    /// 0 that it does not know ([`RegisterStore::own`]).
    ///
    /// # Errors
    ///
    /// Declares nothing on an error. Returns one of these:
    /// - [`MemError::NoRegisterWord`] when the memory holds no register
    ///   word at `real` or at the gate word;
    /// - [`MemError::RegisterReaderRepeated`] when `reader` is a reader of
    ///   the word already.
    pub fn declare_register_reader_gated(
        &mut self,
        real: u64,
        reader: u64,
        kept: u32,
        pass_back: Option<RegisterPassBack>,
        gate: (u64, u32),
    ) -> Result<(), MemError> {
        let (word, bits) = gate;
        self.register_at(word)
            .ok_or(MemError::NoRegisterWord { real: word })?;
        let gate = ReaderGate { word, bits };
        self.insert_register_reader(real, reader, kept, pass_back, Some(gate))
    }

    /// Insert a reader of the register word at `real` in its sorted place.
    fn insert_register_reader(
        &mut self,
        real: u64,
        reader: u64,
        kept: u32,
        pass_back: Option<RegisterPassBack>,
        gate: Option<ReaderGate>,
    ) -> Result<(), MemError> {
        let (file, index) = self
            .register_at(real)
            .ok_or(MemError::NoRegisterWord { real })?;
        let key = |r: &RegisterReader| (r.real, r.reader);
        let at = match self
            .register_readers
            .binary_search_by_key(&(real, reader), key)
        {
            Ok(_) => return Err(MemError::RegisterReaderRepeated { real, reader }),
            Err(at) => at,
        };
        // A bit the reader needs known never reads as a 0 it did not know.
        let pass_back = pass_back.map(|p| RegisterPassBack {
            store: p.store,
            bits: p.bits & !kept,
        });
        let reader = RegisterReader {
            real,
            reader,
            kept,
            pass_back,
            gate,
        };
        self.register_readers.insert(at, reader);
        let passed = pass_back.map_or(0, |p| p.bits);
        self.register_files[file].passed[index] |= passed;
        Ok(())
    }

    /// Declare the store instruction at the effective address `store` a
    /// writer of the register word at `real`.
    ///
    /// After the first such declaration, the word takes a store only from
    /// a declared writer ([`Self::register_store_accepted`]). A word with
    /// no declared writer takes a store from any instruction.
    ///
    /// # Errors
    ///
    /// Declares nothing on an error. Returns one of these:
    /// - [`MemError::NoRegisterWord`] when the memory holds no register
    ///   word at `real`;
    /// - [`MemError::RegisterWriterRepeated`] when `store` is a writer of
    ///   the word already.
    pub fn declare_register_writer(&mut self, real: u64, store: u64) -> Result<(), MemError> {
        self.declare_register_overwriter(real, store, 0)
    }

    /// Declare the store instruction at `store` a writer of the register
    /// word at `real`, as [`Self::declare_register_writer`] does. The store
    /// sets the bits of `overwrites` itself.
    ///
    /// The commit treats an unknown zero as a pass-back bit if any reader
    /// passes that bit back. The rule then preserves the state of the bit.
    /// If the bit is in `overwrites`, [`Self::register_store_accepted`]
    /// does not refuse the store for that bit. The rule must then refuse
    /// the store if the run models an effect of a change to the bit.
    ///
    /// # Errors
    ///
    /// As [`Self::declare_register_writer`].
    pub fn declare_register_overwriter(
        &mut self,
        real: u64,
        store: u64,
        overwrites: u32,
    ) -> Result<(), MemError> {
        self.register_at(real)
            .ok_or(MemError::NoRegisterWord { real })?;
        match self.writer_index(real, store) {
            Ok(_) => Err(MemError::RegisterWriterRepeated { real, store }),
            Err(at) => {
                let writer = RegisterWriter {
                    real,
                    store,
                    overwrites,
                };
                self.register_writers.insert(at, writer);
                Ok(())
            }
        }
    }

    /// The index of the writer `store` of the word at `real` in the sorted
    /// writers, or the index where it goes.
    fn writer_index(&self, real: u64, store: u64) -> Result<usize, usize> {
        self.register_writers
            .binary_search_by_key(&(real, store), |w| (w.real, w.store))
    }

    /// Whether the register word at `real` takes a store from the
    /// instruction at `store`: the word has no declared writer, or
    /// `store` is one.
    fn writer_allowed(&self, real: u64, store: u64) -> bool {
        self.writer_index(real, store).is_ok()
            || !self.register_writers.iter().any(|w| w.real == real)
    }

    /// The overwrite bits of the writer `store` of the word at `real`, or 0
    /// when `store` is no declared writer of the word.
    fn overwritten_by(&self, real: u64, store: u64) -> u32 {
        self.writer_index(real, store)
            .map_or(0, |at| self.register_writers[at].overwrites)
    }

    /// The bits of the register word at `real` that the store at `store`
    /// can pass back unknown.
    fn passed_by(&self, real: u64, store: u64) -> u32 {
        self.register_readers
            .iter()
            .filter(|r| r.real == real)
            .filter_map(|r| r.pass_back)
            .filter(|p| p.store == store)
            .fold(0, |bits, p| bits | p.bits)
    }

    /// The file and the index in it of the register word at `real`.
    fn register_at(&self, real: u64) -> Option<(usize, usize)> {
        self.register_files
            .iter()
            .enumerate()
            .find_map(|(f, file)| {
                file.reals
                    .iter()
                    .position(|&r| r == real)
                    .map(|index| (f, index))
            })
    }

    /// The state of the register word at `real`, or `None` when the memory
    /// holds no register word there.
    ///
    /// The state of a moving word is the one that the last store or host
    /// write left ([`RegisterClock`]). [`Self::register_read`] gives its
    /// value at the memory's tick.
    pub fn register_word(&self, real: u64) -> Option<RegisterWord> {
        let (file, index) = self.register_at(real)?;
        Some(self.register_files[file].words[index])
    }

    /// The register word that holds the byte at `real` for the load of the
    /// instruction at `reader`: the word's real address and its bytes.
    ///
    /// Returns `None` when one of these holds:
    /// - the memory holds no register word at `real`;
    /// - `reader` is not a reader of the word;
    /// - a bit that the reader keeps is not known.
    pub fn register_read(&self, real: u64, reader: u64) -> Option<(u64, &[u8])> {
        let word_real = real & !3;
        let (file, index) = self.register_at(word_real)?;
        let declared = self
            .register_readers
            .binary_search_by_key(&(word_real, reader), |r| (r.real, r.reader))
            .ok()?;
        let file = &self.register_files[file];
        let kept = self.kept_by(&self.register_readers[declared])?;
        (kept & !file.words[index].known == 0).then(|| (word_real, &file.bytes[index][..]))
    }

    /// The bits that `reader` keeps now: its kept bits, and each gated bit
    /// that is not a known 0 in the gate word. Returns `None` when the
    /// memory holds no register word at the gate.
    fn kept_by(&self, reader: &RegisterReader) -> Option<u32> {
        let Some(gate) = reader.gate else {
            return Some(reader.kept);
        };
        let word = self.register_word(gate.word)?;
        let known_zero = word.known & !word.value;
        Some(reader.kept | (gate.bits & !known_zero))
    }

    /// The bytes of the register word at `real`, or `None` when the memory
    /// holds no register word there.
    pub fn register_bytes(&self, real: u64) -> Option<&[u8]> {
        let (file, index) = self.register_at(real)?;
        Some(&self.register_files[file].bytes[index][..])
    }

    /// Whether the device accepts a store of `value` to the register word
    /// at `real` by the instruction at the effective address `store`.
    ///
    /// The answer is `true` when all of these hold:
    /// - `store` passes back or overwrites each unknown bit that is 0 in
    ///   `value` and that the store of any reader passes back;
    /// - the word has no declared writer, or `store` is one
    ///   ([`Self::declare_register_writer`]);
    /// - the rule accepts the store;
    /// - each other register file settles the bytes that the store makes
    ///   the device own (`settle_claim`).
    ///
    /// The commit gives the rule each such bit as passed back, whichever
    /// instruction made the store. The first condition makes the rule judge
    /// the bits that `store` itself owns, except the bits that its
    /// declaration overwrites ([`Self::declare_register_overwriter`]).
    pub fn register_store_accepted(&self, real: u64, value: u32, store: u64) -> bool {
        self.register_at(real).is_some_and(|(f, index)| {
            let file = &self.register_files[f];
            let unknown_zeros = !file.words[index].known & !value;
            let taken = unknown_zeros & file.passed[index];
            let passed = self.passed_by(real, store) | self.overwritten_by(real, store);
            if taken & !passed != 0 || !self.writer_allowed(real, store) {
                return false;
            }
            let Some(after) = file.after_store(file.words.clone(), index, value, self.dma_view())
            else {
                return false;
            };
            let Some(claimed) = file.claimed(&file.words, &after) else {
                return true;
            };
            let mut words = vec![None; self.register_files.len()];
            self.settle_claim(&mut words, &self.dma_windows, f, claimed)
                .is_ok()
        })
    }

    /// Let other register files settle a device's claim on guest bytes.
    ///
    /// A device may write its owned bytes without a guest instruction.
    /// Treat the claim as a write of `claimed` for each other file's expiry.
    /// The expiry sees the overlapping DMA window generations as ended.
    /// The claim assigns no new generation.
    ///
    /// If the batch has already changed a file, use its words in `words`.
    /// Otherwise, use its installed words.
    ///
    /// # Errors
    ///
    /// Returns the real address of the first word of the first file that
    /// cannot settle the claim.
    fn settle_claim(
        &self,
        words: &mut [Option<Vec<RegisterWord>>],
        generations: &BTreeMap<DmaWindow, u64>,
        claimant: usize,
        claimed: ByteRange,
    ) -> Result<(), u64> {
        let (start, length) = (claimed.start().raw(), claimed.length());
        let ended: Vec<u64> = generations
            .iter()
            .filter(|(w, _)| w.written_by(start, length))
            .map(|(_, &generation)| generation)
            .collect();
        let change = RegisterChange {
            ended: &ended,
            written: std::slice::from_ref(&claimed),
            remapped: &[],
        };
        for (f, file) in self.register_files.iter().enumerate() {
            if f == claimant || file.expiry.is_none() {
                continue;
            }
            let current = words[f].take().unwrap_or_else(|| file.words.clone());
            let (after, settled) = file.expired(current, &change);
            if !settled {
                return Err(file.reals.first().copied().unwrap_or_default());
            }
            words[f] = Some(after);
        }
        Ok(())
    }

    /// Whether `[addr, addr + length)` is one register word.
    pub fn is_register(&self, addr: u64, length: u64) -> bool {
        length == 4 && self.register_at(addr).is_some()
    }

    /// Check a staged batch and compute the resulting register words.
    ///
    /// The check follows stage order. A [`RegisterRule`] sees earlier
    /// writes and their DMA window generations. A register store that
    /// claims guest bytes also calls [`Self::settle_claim`].
    /// The drain installs the result through [`Self::install_settlement`].
    ///
    /// # Errors
    ///
    /// Returns the first of these, for the first write that the check
    /// refuses:
    /// - [`MemError::SecondRegisterStore`] for a second store to a
    ///   register word;
    /// - [`MemError::RegisterStoreRefused`] when the device refuses the
    ///   store to a register word;
    /// - each error of [`Self::validate_write`] for any other write;
    /// - [`MemError::OwnedByDevice`] when a device owns a byte of the
    ///   write after the earlier writes of the batch ([`RegisterOwned`]);
    /// - [`MemError::RegisterChangeUnsettled`] when a register file cannot
    ///   settle the DMA windows that the write changes, or the bytes that
    ///   a register store makes its device own ([`Self::settle_claim`]).
    pub(crate) fn settle_batch(
        &self,
        pending: &[StagedWrite],
    ) -> Result<RegisterSettlement, MemError> {
        self.settle_batch_with(pending, &[])
    }

    /// Check a staged batch as [`Self::settle_batch`] does, as though the
    /// writes of `aliases[i]` landed at the same time as `pending[i]`.
    ///
    /// The check judges each write together with its aliases, in stage
    /// order. A register store sees the bytes of the earlier aliases, as it
    /// sees the bytes of the earlier writes. The check does not validate an
    /// alias against the regions. A write with no entry in `aliases` has no
    /// aliases.
    ///
    /// # Errors
    ///
    /// As [`Self::settle_batch`]. An alias gives
    /// [`MemError::OwnedByDevice`] and [`MemError::RegisterChangeUnsettled`]
    /// as a write does.
    pub(crate) fn settle_batch_with(
        &self,
        pending: &[StagedWrite],
        aliases: &[Vec<StagedWrite>],
    ) -> Result<RegisterSettlement, MemError> {
        self.shadow_after(pending, aliases)
            .map(|shadow| RegisterSettlement {
                words: shadow.words,
            })
    }

    /// The register files and the DMA windows as the check of
    /// [`Self::settle_batch_with`] leaves them after the whole batch.
    fn shadow_after(
        &self,
        pending: &[StagedWrite],
        aliases: &[Vec<StagedWrite>],
    ) -> Result<BatchShadow, MemError> {
        let mut shadow = BatchShadow::new(self);
        // A batch with no aliases needs no copy of its writes.
        let timeline = aliases
            .iter()
            .any(|a| !a.is_empty())
            .then(|| AliasTimeline::new(pending, aliases));
        let mut stored = false;
        for (at, w) in pending.iter().enumerate() {
            let addr = w.range.start().raw();
            let also = aliases.get(at).map_or(&[][..], Vec::as_slice);
            let store = self.register_store_of(w);
            if store.is_none() {
                self.validate_write(w.range, w.bytes.len())?;
            }
            if let Some((f, index, value)) = store {
                if stored {
                    return Err(MemError::SecondRegisterStore { real: addr });
                }
                stored = true;
                let file = &self.register_files[f];
                let current = shadow.words[f].take().unwrap_or_else(|| file.words.clone());
                let current_generations = shadow.generations.as_ref().unwrap_or(&self.dma_windows);
                let earlier = timeline.as_ref().map_or(&pending[..at], |t| t.before(at));
                let view = self.dma_view_after(earlier, current_generations);
                let before = file.owned.map(|_| current.clone());
                let after = file
                    .after_store(current, index, value, view)
                    .ok_or(MemError::RegisterStoreRefused { real: addr })?;
                let claimed = before.and_then(|before| file.claimed(&before, &after));
                shadow.words[f] = Some(after);
                if let Some(claimed) = claimed {
                    let generations = shadow.generations.as_ref().unwrap_or(&self.dma_windows);
                    self.settle_claim(&mut shadow.words, generations, f, claimed)
                        .map_err(|real| MemError::RegisterChangeUnsettled { real, addr })?;
                }
            }
            // The plain write alone needs no allocation, so the drain of a
            // batch with no aliases allocates no range list.
            let alias_ranges = also.iter().map(|a| a.range);
            match (store, also.is_empty()) {
                (Some(_), true) => self.settle_joint_write(&mut shadow, &[], addr)?,
                (Some(_), false) => {
                    let joint: Vec<ByteRange> = alias_ranges.collect();
                    self.settle_joint_write(&mut shadow, &joint, addr)?;
                }
                (None, true) => {
                    self.settle_joint_write(&mut shadow, std::slice::from_ref(&w.range), addr)?;
                }
                (None, false) => {
                    let joint: Vec<ByteRange> =
                        std::iter::once(w.range).chain(alias_ranges).collect();
                    self.settle_joint_write(&mut shadow, &joint, addr)?;
                }
            }
        }
        Ok(shadow)
    }

    /// The dry run of host writes after the drain of `pending`, or the
    /// refusal of [`Self::settle_batch`].
    pub(crate) fn dry_run_after(
        &self,
        pending: &[StagedWrite],
    ) -> Result<BatchDryRun<'_>, MemError> {
        Ok(BatchDryRun {
            mem: self,
            shadow: self.shadow_after(pending, &[])?,
        })
    }

    /// The dry run of host writes against this memory as it is now.
    pub fn dry_run(&self) -> BatchDryRun<'_> {
        BatchDryRun {
            mem: self,
            shadow: BatchShadow::new(self),
        }
    }

    /// Judge the ranges of `joint`, written at one time after the earlier
    /// writes of a batch, against the register files, and update `shadow`.
    ///
    /// `addr` is the address that a [`MemError::RegisterChangeUnsettled`]
    /// names.
    fn settle_joint_write(
        &self,
        shadow: &mut BatchShadow,
        joint: &[ByteRange],
        addr: u64,
    ) -> Result<(), MemError> {
        let written_by = |win: &DmaWindow| {
            joint
                .iter()
                .any(|r| win.written_by(r.start().raw(), r.length()))
        };
        if let Some(owned) = joint
            .iter()
            .find_map(|r| self.batch_owned_error(&shadow.words, r.start().raw(), r.length()))
        {
            return Err(owned);
        }
        if !self.dma_windows.keys().any(&written_by) {
            return Ok(());
        }
        let generations = shadow
            .generations
            .get_or_insert_with(|| self.dma_windows.clone());
        let ended = Self::renew_generations_where(generations, &mut shadow.clock, written_by);
        let change = RegisterChange {
            ended: &ended,
            written: joint,
            remapped: &[],
        };
        for (f, file) in self.register_files.iter().enumerate() {
            if file.expiry.is_none() {
                continue;
            }
            let current = shadow.words[f].take().unwrap_or_else(|| file.words.clone());
            let (after, settled) = file.expired(current, &change);
            if !settled {
                return Err(MemError::RegisterChangeUnsettled {
                    real: file.reals.first().copied().unwrap_or_default(),
                    addr,
                });
            }
            shadow.words[f] = Some(after);
        }
        Ok(())
    }

    /// The register file, the word index and the stored value of `write`,
    /// or `None` when it is not a store of 4 bytes to one register word.
    fn register_store_of(&self, write: &StagedWrite) -> Option<(usize, usize, u32)> {
        let bytes: [u8; 4] = write.bytes.as_slice().try_into().ok()?;
        let (file, index) = self
            .register_at(write.range.start().raw())
            .filter(|_| write.range.length() == 4)?;
        Some((file, index, u32::from_be_bytes(bytes)))
    }

    /// Compute the words that each register file holds after a hypervisor
    /// answer, or the real address of the first word of the first file
    /// that cannot settle it.
    ///
    /// The answer writes `writes` and makes the DMA window changes of
    /// `changes`. A file whose device owns a byte of `writes` cannot settle
    /// the answer ([`RegisterOwned`]). The expiry of each file gets
    /// `writes`, each device that a change names, and the committed
    /// generation of each window that a write overlaps or that such a
    /// device holds.
    pub(crate) fn settle_change(
        &self,
        writes: &[ByteRange],
        changes: &[DmaWindowChange],
    ) -> ChangeSettlement {
        let mut settlement = RegisterSettlement {
            words: vec![None; self.register_files.len()],
        };
        let owned = writes
            .iter()
            .find_map(|r| self.owned_in(r.start().raw(), r.length()));
        if let Some((_, real)) = owned {
            return ChangeSettlement::Unsettled { real };
        }
        if self.register_files.iter().all(|f| f.expiry.is_none()) {
            return ChangeSettlement::Settled(settlement);
        }
        let devices: Vec<(u64, u64)> = changes
            .iter()
            .map(|change| match *change {
                DmaWindowChange::Map(w) => (w.bus, w.device),
                DmaWindowChange::Unmap { bus, device, .. }
                | DmaWindowChange::Close { bus, device } => (bus, device),
            })
            .collect();
        let ended: Vec<u64> = self
            .dma_windows
            .iter()
            .filter(|(w, _)| {
                devices.contains(&(w.bus, w.device))
                    || writes
                        .iter()
                        .any(|r| w.written_by(r.start().raw(), r.length()))
            })
            .map(|(_, &generation)| generation)
            .collect();
        let change = RegisterChange {
            ended: &ended,
            written: writes,
            remapped: &devices,
        };
        for (slot, file) in settlement.words.iter_mut().zip(&self.register_files) {
            if file.expiry.is_none() || ended.is_empty() {
                continue;
            }
            let (after, settled) = file.expired(file.words.clone(), &change);
            if !settled {
                let real = file.reals.first().copied().unwrap_or_default();
                return ChangeSettlement::Unsettled { real };
            }
            *slot = Some(after);
        }
        ChangeSettlement::Settled(settlement)
    }

    /// Returns the address of the first register file that refuses a hypervisor answer.
    pub fn unsettled_by(&self, writes: &[ByteRange], changes: &[DmaWindowChange]) -> Option<u64> {
        match self.settle_change(writes, changes) {
            ChangeSettlement::Settled(_) => None,
            ChangeSettlement::Unsettled { real } => Some(real),
        }
    }

    /// Apply one write of a staging batch that [`Self::settle_batch`]
    /// accepted. A store to a register word changes no word here, because
    /// the drain installs the words that the check computed. Any other
    /// write goes to [`Self::apply_validated`].
    ///
    /// # Errors
    ///
    /// As [`Self::validate_write`].
    pub(crate) fn apply_settled(&mut self, write: &StagedWrite) -> Result<(), MemError> {
        if !self.register_files.is_empty() && self.register_store_of(write).is_some() {
            return Ok(());
        }
        self.apply_validated(write.range, write.bytes.as_slice())
    }

    /// Feed each register word's address, value and known bits, then the
    /// value and known bits of each record word, to `hasher`. A memory
    /// with no register file feeds nothing.
    pub(crate) fn hash_registers(&self, hasher: &mut crate::hash::Fnv1aHasher) {
        for file in &self.register_files {
            for (real, word) in file.reals.iter().zip(&file.words) {
                hasher.write(&real.to_le_bytes());
                hasher.write(&word.value.to_le_bytes());
                hasher.write(&word.known.to_le_bytes());
            }
            for word in file.words.iter().skip(file.reals.len()) {
                hasher.write(&word.value.to_le_bytes());
                hasher.write(&word.known.to_le_bytes());
            }
        }
    }

    /// Install the words of `settlement` in the register files, and reset
    /// the cached hash when a word changed.
    pub(crate) fn install_settlement(&mut self, settlement: RegisterSettlement) {
        let mut changed = false;
        for (file, words) in self.register_files.iter_mut().zip(settlement.words) {
            if let Some(words) = words.filter(|w| *w != file.words) {
                file.set(words, self.register_tick);
                changed = true;
            }
        }
        if changed {
            self.cached_hash.set(None);
            self.refresh_owned();
        }
    }

    /// Return each register word to its state at the declaration.
    pub(crate) fn reset_registers(&mut self) {
        for file in &mut self.register_files {
            let initial = file.initial.clone();
            file.set(initial, self.register_tick);
        }
        self.refresh_owned();
    }
}

/// The first byte of `[addr, addr + length)` that a range of `ranges`
/// holds, with the first word of that range's file.
fn first_owned(ranges: &[(u64, u64, u64)], addr: u64, length: u64) -> Option<(u64, u64)> {
    let end = addr.saturating_add(length);
    // An empty range holds no byte, so no device owns a byte of it.
    ranges
        .iter()
        .filter(|&&(start, stop, _)| addr < end && start < end && addr < stop)
        .map(|&(start, _, owner)| (start.max(addr), owner))
        .min()
}

/// The state of the register files and the DMA windows after the earlier
/// writes of a batch, as [`GuestMemory::settle_batch_with`] keeps it.
#[derive(Debug, Clone)]
struct BatchShadow {
    /// The words of each file that the batch changed, or `None` for a
    /// file that it did not change.
    words: Vec<Option<Vec<RegisterWord>>>,
    /// The window generations, copied at the first write that renews a
    /// window.
    generations: Option<BTreeMap<DmaWindow, u64>>,
    /// The DMA clock after the earlier writes.
    clock: u64,
}

impl BatchShadow {
    /// The state of `mem` before any write of a batch.
    fn new(mem: &GuestMemory) -> Self {
        Self {
            words: vec![None; mem.register_files.len()],
            generations: None,
            clock: mem.dma_clock,
        }
    }
}

/// The writes of a batch with the aliases of each write after it, for the
/// view of a register store.
struct AliasTimeline {
    /// Each staged write, then its aliases, in stage order.
    writes: Vec<StagedWrite>,
    /// The index in `writes` of each staged write.
    starts: Vec<usize>,
}

impl AliasTimeline {
    fn new(pending: &[StagedWrite], aliases: &[Vec<StagedWrite>]) -> Self {
        let mut writes = Vec::new();
        let mut starts = Vec::with_capacity(pending.len());
        for (at, w) in pending.iter().enumerate() {
            starts.push(writes.len());
            writes.push(w.clone());
            writes.extend(aliases.get(at).into_iter().flatten().cloned());
        }
        Self { writes, starts }
    }

    /// The writes and the aliases before the staged write at `at`.
    fn before(&self, at: usize) -> &[StagedWrite] {
        // `new` keeps one start per staged write, each at most `writes.len()`,
        // and the one caller takes `at` from the batch the timeline holds.
        &self.writes[..self.starts[at]]
    }
}

/// The register files and the DMA windows of a memory. The dry run judges
/// and lands host writes one at a time, and it writes no byte.
///
/// A host write lands on its own ([`GuestMemory::apply_commit`]). A caller
/// that lands several host writes after a batch judges them first, in its
/// own order.
#[derive(Debug, Clone)]
pub struct BatchDryRun<'a> {
    mem: &'a GuestMemory,
    shadow: BatchShadow,
}

impl BatchDryRun<'_> {
    /// The refusal that a register file gives `ranges` written at one
    /// time, or `Ok`. The dry run does not change.
    ///
    /// # Errors
    ///
    /// - [`MemError::OwnedByDevice`] when a device owns a byte of a range;
    /// - [`MemError::RegisterChangeUnsettled`] when a register file cannot
    ///   settle the DMA windows that the ranges change. Its `addr` is the
    ///   start of the first range.
    pub fn judge(&self, ranges: &[ByteRange]) -> Result<(), MemError> {
        let addr = ranges.first().map_or(0, |r| r.start().raw());
        self.mem
            .settle_joint_write(&mut self.shadow.clone(), ranges, addr)
    }

    /// Land a host write over `range` in the dry run, as
    /// [`GuestMemory::apply_commit`] lands it. A refused write changes
    /// nothing.
    ///
    /// # Errors
    ///
    /// - each error of [`GuestMemory::validate_write`];
    /// - each error of [`Self::judge`].
    pub fn write(&mut self, range: ByteRange) -> Result<(), MemError> {
        let length = usize::try_from(range.length()).map_err(|_| MemError::LengthMismatch)?;
        self.mem.validate_write(range, length)?;
        let mut after = self.shadow.clone();
        self.mem.settle_joint_write(
            &mut after,
            std::slice::from_ref(&range),
            range.start().raw(),
        )?;
        self.shadow = after;
        Ok(())
    }
}

/// The number of ranges of `ranges` that hold the byte at `byte`.
fn count_owners(ranges: &[(u64, u64, u64)], byte: u64) -> u32 {
    let count = ranges
        .iter()
        .filter(|&&(start, stop, _)| start <= byte && byte < stop)
        .count();
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// [`MemError::OwnedByDevice`] for the first byte of `[addr, addr + length)`
/// that a range of `ranges` holds.
fn owned_error_in(ranges: &[(u64, u64, u64)], addr: u64, length: u64) -> Option<MemError> {
    let (addr, real) = first_owned(ranges, addr, length)?;
    Some(MemError::OwnedByDevice {
        addr,
        real,
        owners: count_owners(ranges, addr),
    })
}
