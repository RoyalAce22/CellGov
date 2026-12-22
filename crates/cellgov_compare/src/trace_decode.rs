//! Shared location information for binary trace decode failures.

use cellgov_trace::DecodeError;

/// A record in a run's own trace stream failed to decode.
///
/// The records before the error form a prefix. They can show a disagreement
/// but cannot establish that the full traces agree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("trace record {index} at byte offset {offset} failed to decode: {source}")]
pub struct TraceDecodeError {
    /// Zero-based index of the record that failed, counting every
    /// record kind in the stream.
    pub index: usize,
    /// Byte offset of that record's first byte in the trace stream.
    pub offset: usize,
    /// The decoder's own reason.
    #[source]
    pub source: DecodeError,
}
