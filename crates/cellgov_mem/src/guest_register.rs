//! Modelled registers: words of an unmodelled span that hold the state of
//! a device's registers.
//!
//! A loader declares the words of one device as a register file, with the
//! rule that applies a store to them. A word holds a value and the bits of
//! the value that are known. A load gets the word only for a declared
//! reader, and only while the bits that the reader keeps are known. Every
//! other load stops at the span. The words are guest state, so the content
//! hash covers them.
//!
//! A store of a whole aligned word commits through the commit pipeline,
//! and the rule changes the words or refuses the store. Only the staging
//! drain applies the store, after it validates the batch.
//! [`GuestMemory::apply_commit`] refuses a register word, so a host write
//! cannot change a device's state. The commit pipeline does not know
//! which instruction made a store. So the unit that runs the store asks
//! [`GuestMemory::register_store_accepted`] first, and stops at the span
//! when the answer is `false`.

use super::{DmaView, DmaWindow, DmaWindowChange, GuestMemory, MemError};
use crate::range::ByteRange;
use crate::staging::StagedWrite;

/// Whether a write of `writes` writes a byte of `window`.
fn overlapped_by(window: &DmaWindow, writes: &[StagedWrite]) -> bool {
    writes
        .iter()
        .any(|w| window.written_by(w.range.start().raw(), w.range.length()))
}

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

/// The rule of a register file, which applies a store to its words.
///
/// The rule applies `store` to the word at `index` of `words`, which holds
/// the words in the order of the declaration, then the record words of the
/// file. It returns `false` when the device refuses the store. The memory gives the rule a copy of the words
/// and keeps the copy only when the rule returns `true`.
///
/// The rule can read the memory that a device reads by DMA through `dma`,
/// which views committed memory.
///
/// The commit pipeline calls the rule once to validate a store and again
/// to apply it, so the result must depend only on the arguments. The
/// `dma` of the validation also holds the writes of the batch that land
/// before the store. So the validation and the apply read the same bytes.
pub type RegisterRule =
    fn(words: &mut [RegisterWord], index: usize, store: RegisterStore, dma: DmaView<'_>) -> bool;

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

/// The expiry of a register file, which forgets the facts that its record
/// words rest on when the change ends the generation of a DMA window.
///
/// `words` holds the words of the file, then its record words, as the
/// rule gets them. The record can rest on generations, on bytes of guest
/// memory, or on the windows of a device. The expiry changes the words
/// only when the change ends what its record rests on. It returns `false`
/// when the file cannot settle the change, because the device could then
/// act with no later load or store to its words. It returns `false` only
/// when one of these holds:
/// - its record names a generation of `ended`;
/// - its record holds a byte of `written`;
/// - its record rests on a window of a device of `remapped`.
///
/// A staged write also ends the new generation that an earlier write of
/// its batch gave a window, and the validation of the batch does not
/// judge that generation. The validation judges each byte of `written`:
/// for a write whose windows each have an earlier write of the batch, it
/// calls the expiry with an empty `ended`.
///
/// The memory calls the expiry in the commit that changed the windows,
/// after the change and before the commit is hashed. So the stored words
/// hold what a load returns, and a load stays a plain read. The memory
/// also calls it on a copy of the words before the change, to refuse a
/// change that the file cannot settle:
/// - the validation of a staged batch refuses such a write;
/// - [`GuestMemory::apply_commit`] and
///   [`GuestMemory::apply_dma_window_change`] refuse such a change;
/// - [`GuestMemory::unsettled_by`] names such a hypervisor change.
///
/// The result must depend only on the arguments.
pub type RegisterExpiry = fn(words: &mut [RegisterWord], change: &RegisterChange<'_>) -> bool;

/// The generations that a run of staged writes ends, and the ranges of
/// the writes.
struct WriteChange {
    ended: Vec<u64>,
    written: Vec<ByteRange>,
}

/// The register store among the staged writes of a batch.
#[derive(Clone, Copy)]
struct BatchStore {
    /// The index of the store in the batch.
    at: usize,
    /// The index of the register file that the store reaches.
    file: usize,
    /// The index of the word in that file.
    index: usize,
    /// The value that the store writes.
    value: u32,
}

impl WriteChange {
    fn as_change(&self) -> RegisterChange<'_> {
        RegisterChange {
            ended: &self.ended,
            written: &self.written,
            remapped: &[],
        }
    }
}

/// The words of one device that one rule changes.
#[derive(Debug, Clone)]
pub(crate) struct RegisterFile {
    /// The real address of each word, in the order of the declaration.
    reals: Vec<u64>,
    /// The state of each word, then the record words. No address holds a
    /// record word, so only the rule reads and changes it.
    words: Vec<RegisterWord>,
    /// The value of each word, big-endian, for the views of loads.
    bytes: Vec<[u8; 4]>,
    /// For each word, the unknown bits that a declared reader can store
    /// back unchanged.
    passed: Vec<u32>,
    /// The state of each word at the declaration.
    initial: Vec<RegisterWord>,
    rule: RegisterRule,
    expiry: Option<RegisterExpiry>,
}

impl RegisterFile {
    fn set(&mut self, words: Vec<RegisterWord>) {
        self.bytes = words.iter().map(|w| w.value.to_be_bytes()).collect();
        self.words = words;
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
        let store = self.store(&words, index, value);
        (self.rule)(&mut words, index, store, dma).then_some(words)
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
            Some(expiry) if !change.ended.is_empty() => expiry(&mut words, change),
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
        };
        file.set(states);
        self.register_files.push(file);
        self.cached_hash.set(None);
        Ok(())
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
    /// The commit does not know which instruction made a store. So it gives
    /// the rule each unknown 0 bit that a reader's store passes back as
    /// passed back, and the rule keeps the state of that bit. For a bit of
    /// `overwrites`, [`Self::register_store_accepted`] accepts that form of
    /// the store. The caller must make sure that the rule accepts the store
    /// only when a change of such a bit has no effect that the run models.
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
        let kept = self.register_readers[declared].kept;
        (kept & !file.words[index].known == 0).then(|| (word_real, &file.bytes[index][..]))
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
    /// - the rule accepts the store.
    ///
    /// The commit gives the rule each such bit as passed back, whichever
    /// instruction made the store. The first condition makes the rule judge
    /// the bits that `store` itself owns, except the bits that its
    /// declaration overwrites ([`Self::declare_register_overwriter`]).
    pub fn register_store_accepted(&self, real: u64, value: u32, store: u64) -> bool {
        self.register_at(real).is_some_and(|(file, index)| {
            let file = &self.register_files[file];
            let unknown_zeros = !file.words[index].known & !value;
            let taken = unknown_zeros & file.passed[index];
            let passed = self.passed_by(real, store) | self.overwritten_by(real, store);
            taken & !passed == 0
                && self.writer_allowed(real, store)
                && file
                    .after_store(file.words.clone(), index, value, self.dma_view())
                    .is_some()
        })
    }

    /// Whether `[addr, addr + length)` is one register word.
    pub fn is_register(&self, addr: u64, length: u64) -> bool {
        length == 4 && self.register_at(addr).is_some()
    }

    /// Validate a store of `bytes` to the register word at `addr`, after
    /// the writes of `earlier`. Returns `None` when the range is not one
    /// register word.
    ///
    /// The rule gets the words after the expiry that the writes of
    /// `earlier` run at the apply.
    pub(crate) fn validate_register_store(
        &self,
        addr: u64,
        bytes: &[u8],
        earlier: &[StagedWrite],
    ) -> Option<Result<(), MemError>> {
        let (file, index) = self.register_at(addr).filter(|_| bytes.len() == 4)?;
        let value = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let refused = MemError::RegisterStoreRefused { real: addr };
        let file = &self.register_files[file];
        let change = self.write_change(earlier, &[]);
        let (words, _) = file.expired(file.words.clone(), &change.as_change());
        Some(
            file.after_store(words, index, value, self.dma_view_after(earlier))
                .map(|_| ())
                .ok_or(refused),
        )
    }

    /// The change that the staged writes of `writes` make after the
    /// writes of `before`. It ends the committed generation of each DMA
    /// window that a write of `writes` overlaps and no write of `before`
    /// overlaps.
    fn write_change(&self, writes: &[StagedWrite], before: &[StagedWrite]) -> WriteChange {
        WriteChange {
            ended: self
                .dma_windows
                .iter()
                .filter(|(w, _)| overlapped_by(w, writes) && !overlapped_by(w, before))
                .map(|(_, &generation)| generation)
                .collect(),
            written: writes.iter().map(|w| w.range).collect(),
        }
    }

    /// Validate that each register file settles the DMA windows that a
    /// write over `range` changes, after the writes of `earlier`.
    ///
    /// The check runs the expiry of each file on a copy of its words. The
    /// copy holds the words after the writes of `earlier`, and after the
    /// register store of `earlier` when that store reaches the file. The
    /// expiry gets `range` and the committed generation of each window
    /// that the write overlaps and no write of `earlier` overlaps. It runs
    /// when the write overlaps a window, also when it then gets no
    /// generation, because the apply runs it for each such write.
    ///
    /// A write after that register store is refused when it overlaps a
    /// window that a write before the store overlaps. The validation of
    /// the store reads that window's generation as pending, so it cannot
    /// know what the store records.
    ///
    /// # Errors
    ///
    /// Returns [`MemError::RegisterChangeUnsettled`] for the first file
    /// that does not settle the write.
    pub(crate) fn validate_settled_write(
        &self,
        range: ByteRange,
        earlier: &[StagedWrite],
    ) -> Result<(), MemError> {
        let (start, length) = (range.start().raw(), range.length());
        let windows: Vec<(&DmaWindow, u64)> = self
            .dma_windows
            .iter()
            .filter(|(w, _)| w.written_by(start, length))
            .map(|(w, &generation)| (w, generation))
            .collect();
        if windows.is_empty() || self.register_files.iter().all(|f| f.expiry.is_none()) {
            return Ok(());
        }
        let ended: Vec<u64> = windows
            .iter()
            .filter(|(w, _)| !overlapped_by(w, earlier))
            .map(|&(_, generation)| generation)
            .collect();
        let change = RegisterChange {
            ended: &ended,
            written: &[range],
            remapped: &[],
        };
        let store = self.batch_register_store(earlier);
        for (f, file) in self.register_files.iter().enumerate() {
            let Some(expiry) = file.expiry else {
                continue;
            };
            let unsettled = || MemError::RegisterChangeUnsettled {
                real: file.reals.first().copied().unwrap_or_default(),
                addr: start,
            };
            let store = store.filter(|s| s.file == f);
            let mut words = self
                .words_before_write(file, store, &windows, earlier)
                .ok_or_else(unsettled)?;
            // The apply runs the expiry with `range` also when `ended` is
            // empty: it ends the generation that an earlier write of the
            // batch gave each window ([`Self::renew_written_windows`]).
            if !expiry(&mut words, &change) {
                return Err(unsettled());
            }
        }
        Ok(())
    }

    /// The register store among the writes of `earlier`, or `None` when
    /// none of them is one. A batch holds at most one register store.
    fn batch_register_store(&self, earlier: &[StagedWrite]) -> Option<BatchStore> {
        earlier.iter().enumerate().find_map(|(at, e)| {
            let (file, index) = self
                .register_at(e.range.start().raw())
                .filter(|_| e.range.length() == 4)?;
            let value = u32::from_be_bytes(e.bytes.as_slice().try_into().ok()?);
            Some(BatchStore {
                at,
                file,
                index,
                value,
            })
        })
    }

    /// The words of `file` as the expiry of a write gets them: after the
    /// writes of `earlier`, and after `store` when it reaches `file`.
    /// Returns `None` when a write after the store overlaps a window that
    /// a write before the store overlaps, which `windows` lists.
    fn words_before_write(
        &self,
        file: &RegisterFile,
        store: Option<BatchStore>,
        windows: &[(&DmaWindow, u64)],
        earlier: &[StagedWrite],
    ) -> Option<Vec<RegisterWord>> {
        let Some(store) = store else {
            let prior = self.write_change(earlier, &[]);
            return Some(file.expired(file.words.clone(), &prior.as_change()).0);
        };
        let (before, after) = (&earlier[..store.at], &earlier[store.at + 1..]);
        if windows.iter().any(|(w, _)| overlapped_by(w, before)) {
            return None;
        }
        let prior = self.write_change(before, &[]);
        let (base, _) = file.expired(file.words.clone(), &prior.as_change());
        let stored = file
            .after_store(
                base.clone(),
                store.index,
                store.value,
                self.dma_view_after(before),
            )
            .unwrap_or(base);
        let prior = self.write_change(after, before);
        Some(file.expired(stored, &prior.as_change()).0)
    }

    /// The real address of the first word of the first register file that
    /// cannot settle a hypervisor answer, or `None` when each file settles
    /// it.
    ///
    /// The answer writes `writes` and makes the DMA window changes of
    /// `changes`. The expiry of each file gets `writes`, each device that
    /// a change names, and the committed generation of each window that a
    /// write overlaps or that such a device holds.
    pub fn unsettled_by(&self, writes: &[ByteRange], changes: &[DmaWindowChange]) -> Option<u64> {
        if self.register_files.iter().all(|f| f.expiry.is_none()) {
            return None;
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
        self.register_files
            .iter()
            .find(|f| !f.expired(f.words.clone(), &change).1)
            .map(|f| f.reals.first().copied().unwrap_or_default())
    }

    /// Apply one write of a staging batch that [`Self::validate_commit`]
    /// accepted. A store to a register word goes through the device's
    /// rule, and any other write goes to [`Self::apply_validated`].
    ///
    /// # Errors
    ///
    /// As [`Self::validate_commit`].
    ///
    /// # Panics
    ///
    /// Panics when a register file does not settle the write, as
    /// [`Self::expire_registers`] states.
    pub(crate) fn apply_staged(&mut self, range: ByteRange, bytes: &[u8]) -> Result<(), MemError> {
        if range.length() == 4 && !self.register_files.is_empty() {
            if let Some(applied) = self.apply_register_store(range.start().raw(), bytes) {
                return applied;
            }
        }
        self.apply_validated(range, bytes)
    }

    /// Apply a store of `bytes` to the register word at `addr`. Returns
    /// `None`, and changes nothing, when the range is not one register
    /// word.
    fn apply_register_store(&mut self, addr: u64, bytes: &[u8]) -> Option<Result<(), MemError>> {
        let (file, index) = self.register_at(addr).filter(|_| bytes.len() == 4)?;
        let value = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let current = self.register_files[file].words.clone();
        let Some(words) =
            self.register_files[file].after_store(current, index, value, self.dma_view())
        else {
            return Some(Err(MemError::RegisterStoreRefused { real: addr }));
        };
        self.register_files[file].set(words);
        self.cached_hash.set(None);
        Some(Ok(()))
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

    /// Run the expiry of each register file over its words for `change`.
    /// The caller resets the cached hash.
    ///
    /// Each caller ends only generations that each file settles:
    /// - [`Self::apply_commit`] and [`Self::apply_dma_window_change`]
    ///   refuse a change that a file cannot settle before they change
    ///   anything;
    /// - [`Self::validate_commit`] refuses such a write of a staged batch
    ///   before the drain applies the batch.
    ///
    /// # Panics
    ///
    /// Panics when a file does not settle `change`. This means that the
    /// validation of a staged batch and the expiry disagree: the expiry
    /// refuses a change that its record does not rest on
    /// ([`RegisterExpiry`]).
    pub(crate) fn expire_registers(&mut self, change: &RegisterChange<'_>) {
        if change.ended.is_empty() {
            return;
        }
        for file in &mut self.register_files {
            let (words, settled) = file.expired(file.words.clone(), change);
            assert!(
                settled,
                "a register file does not settle {:?} after its validation accepted the change",
                change.ended
            );
            if words != file.words {
                file.set(words);
            }
        }
    }

    /// Return each register word to its state at the declaration.
    pub(crate) fn reset_registers(&mut self) {
        for file in &mut self.register_files {
            let initial = file.initial.clone();
            file.set(initial);
        }
    }
}
