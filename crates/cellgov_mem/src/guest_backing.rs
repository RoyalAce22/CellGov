//! The stored bytes of a region: one flat run, or pieces that exist only
//! where a write gave a byte other than zero.
//!
//! A clone shares the bytes. A later write copies the flat run, or only the
//! pieces that it reaches.

use std::borrow::Cow;
use std::ops::Range;
use std::sync::Arc;

use super::{DirtyPages, RESET_PAGE_BITS, RESET_PAGE_SIZE};

/// The size of one piece. Each hashed page lies in one piece.
pub(super) const PIECE_BYTES: usize = 1 << 20;

const _: () = assert!(PIECE_BYTES.is_multiple_of(RESET_PAGE_SIZE));

/// The bytes of each piece that has no storage.
static ZEROS: [u8; PIECE_BYTES] = [0; PIECE_BYTES];

/// The stored bytes of a region.
#[derive(Debug, Clone)]
pub(super) enum Backing {
    /// All the bytes in one run.
    Flat(Arc<Vec<u8>>),
    /// The bytes in pieces of [`PIECE_BYTES`].
    Pieces(Pieces),
}

/// The bytes of a region in pieces.
#[derive(Debug, Clone)]
pub(super) struct Pieces {
    size: usize,
    /// One entry for each piece. A piece with no storage reads as zeros.
    table: Arc<Vec<Option<Arc<Vec<u8>>>>>,
}

impl Pieces {
    /// The offsets of the bytes of piece `index`.
    fn range(&self, index: usize) -> Range<usize> {
        let start = index * PIECE_BYTES;
        start..(start + PIECE_BYTES).min(self.size)
    }

    /// The number of pieces with storage.
    #[cfg(test)]
    pub(super) fn stored(&self) -> usize {
        self.table.iter().flatten().count()
    }

    /// Writes `bytes` at `offset` into the pieces, and passes the offset and
    /// the length of each part that it stored to `mark`.
    #[inline]
    fn write(&mut self, offset: usize, bytes: &[u8], mut mark: impl FnMut(usize, usize)) {
        assert!(
            offset + bytes.len() <= self.size,
            "a write past the end of the region"
        );
        let (mut at, mut rest) = (offset, bytes);
        while !rest.is_empty() {
            let index = at / PIECE_BYTES;
            let piece = self.range(index);
            let (part, after) = rest.split_at(rest.len().min(piece.end - at));
            if self.table[index].is_some() || part.iter().any(|&b| b != 0) {
                let entry = &mut Arc::make_mut(&mut self.table)[index];
                let run = entry.get_or_insert_with(|| Arc::new(vec![0; piece.len()]));
                let from = at - piece.start;
                Arc::make_mut(run)[from..from + part.len()].copy_from_slice(part);
                mark(at, part.len());
            }
            at += part.len();
            rest = after;
        }
    }

    fn piece(&self, index: usize) -> &[u8] {
        match &self.table[index] {
            Some(bytes) => bytes,
            None => &ZEROS[..self.range(index).len()],
        }
    }
}

impl Backing {
    /// `size` zero bytes in one run.
    pub(super) fn flat(size: usize) -> Self {
        Self::Flat(Arc::new(vec![0; size]))
    }

    /// `size` zero bytes in pieces, none of which has storage.
    pub(super) fn pieces(size: usize) -> Self {
        Self::Pieces(Pieces {
            size,
            table: Arc::new(vec![None; size.div_ceil(PIECE_BYTES)]),
        })
    }

    #[inline]
    pub(super) fn len(&self) -> usize {
        match self {
            Self::Flat(bytes) => bytes.len(),
            Self::Pieces(pieces) => pieces.size,
        }
    }

    /// The contiguous run that starts at offset 0.
    #[inline]
    pub(super) fn first_run(&self) -> &[u8] {
        match self {
            Self::Flat(bytes) => bytes,
            Self::Pieces(pieces) if pieces.size == 0 => &[],
            Self::Pieces(pieces) => pieces.piece(0),
        }
    }

    /// The bytes at `range`. A range in one run of [`Self::run_at`] is
    /// borrowed.
    ///
    /// # Panics
    ///
    /// Panics when `range` runs past the end.
    #[inline]
    pub(super) fn slice(&self, range: Range<usize>) -> Cow<'_, [u8]> {
        match self {
            Self::Flat(bytes) => Cow::Borrowed(&bytes[range]),
            Self::Pieces(pieces) => {
                assert!(
                    range.end <= pieces.size,
                    "a range past the end of the region"
                );
                let mut runs = self.runs(range.clone());
                let first = runs.next().map_or(&[][..], |(_, bytes)| bytes);
                if first.len() == range.len() {
                    return Cow::Borrowed(first);
                }
                let mut whole = Vec::with_capacity(range.len());
                whole.extend_from_slice(first);
                runs.for_each(|(_, bytes)| whole.extend_from_slice(bytes));
                Cow::Owned(whole)
            }
        }
    }

    /// The contiguous runs of bytes in `range`, each with the offset of its
    /// first byte. The runs sit end to end, and the iterator stops at the end
    /// of the region.
    pub(super) fn runs(&self, range: Range<usize>) -> impl Iterator<Item = (usize, &[u8])> {
        let end = range.end.min(self.len());
        let mut at = range.start;
        std::iter::from_fn(move || {
            if at >= end {
                return None;
            }
            let (base, bytes) = self.run_at(at);
            let run = (at, &bytes[at - base..bytes.len().min(end - base)]);
            at += run.1.len();
            Some(run)
        })
    }

    /// The whole contiguous run that holds the byte at `offset`, with the
    /// offset of its first byte.
    ///
    /// # Panics
    ///
    /// Panics when `offset` is past the end.
    #[inline]
    pub(super) fn run_at(&self, offset: usize) -> (usize, &[u8]) {
        match self {
            Self::Flat(bytes) => (0, bytes),
            Self::Pieces(pieces) => {
                let index = offset / PIECE_BYTES;
                (index * PIECE_BYTES, pieces.piece(index))
            }
        }
    }

    /// Writes `bytes` at `offset`, and passes the first and the last page of
    /// each part that it stored to `stored`.
    ///
    /// Zeros over a piece with no storage store nothing, because the piece
    /// reads as zeros already.
    ///
    /// # Panics
    ///
    /// Panics when the write runs past the end.
    #[inline]
    pub(super) fn write(
        &mut self,
        offset: usize,
        bytes: &[u8],
        mut stored: impl FnMut(usize, usize),
    ) {
        if bytes.is_empty() {
            return;
        }
        let mut mark = |at: usize, len: usize| {
            stored(at >> RESET_PAGE_BITS, (at + len - 1) >> RESET_PAGE_BITS);
        };
        match self {
            Self::Flat(run) => {
                Arc::make_mut(run)[offset..offset + bytes.len()].copy_from_slice(bytes);
                mark(offset, bytes.len());
            }
            Self::Pieces(pieces) => pieces.write(offset, bytes, mark),
        }
    }

    /// The same bytes in storage that this backing does not share. `dirty`
    /// holds every page that a write stored since the last reset.
    pub(super) fn deep_copy(&self, dirty: &DirtyPages) -> Self {
        match self {
            Self::Flat(run) => {
                let mut bytes = vec![0; run.len()];
                dirty.for_each_set(|p| {
                    let off = p << RESET_PAGE_BITS;
                    let page = off..(off + RESET_PAGE_SIZE).min(run.len());
                    bytes[page.clone()].copy_from_slice(&run[page]);
                });
                Self::Flat(Arc::new(bytes))
            }
            Self::Pieces(pieces) => {
                let copies = pieces
                    .table
                    .iter()
                    .map(|piece| piece.as_ref().map(|bytes| Arc::new(bytes.to_vec())));
                Self::Pieces(Pieces {
                    size: pieces.size,
                    table: Arc::new(copies.collect()),
                })
            }
        }
    }

    /// Makes each byte zero again. `dirty` holds every page that a write
    /// stored since the last reset.
    ///
    /// # Panics
    ///
    /// Panics when the region is one flat run that a clone shares.
    pub(super) fn reset(&mut self, dirty: &DirtyPages) {
        match self {
            Self::Flat(run) => {
                let bytes = Arc::get_mut(run).expect(
                    "Region::reset_for_reuse requires unique ownership; an outstanding snapshot \
                     is holding the Arc",
                );
                let len = bytes.len();
                dirty.for_each_set(|p| {
                    let off = p << RESET_PAGE_BITS;
                    bytes[off..(off + RESET_PAGE_SIZE).min(len)].fill(0);
                });
            }
            Self::Pieces(pieces) => {
                if pieces.table.iter().any(Option::is_some) {
                    pieces.table = Arc::new(vec![None; pieces.table.len()]);
                }
            }
        }
    }
}
