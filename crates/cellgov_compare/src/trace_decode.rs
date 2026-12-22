//! Shared location information for binary trace decode failures.

use cellgov_trace::DecodeError;

/// A record in a run's own trace stream failed to decode.
///
/// This workspace's encoder wrote the stream. A bad record in the stream of a run in
/// this process is a host invariant break. A bad record in a saved trace file can
/// also mean that the file is damaged. The records before it are only a prefix, and a
/// comparison over that prefix can mask or fabricate a divergence at the cut.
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
