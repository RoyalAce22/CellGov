//! Bounded raw decoder scans with replayable, versioned results.

use std::convert::Infallible;

use serde::{Deserialize, Serialize};

use crate::sweep::{sweep_finite, DecodePanic, FiniteCase, FiniteSweepError, FiniteVerdict};

/// Version of the normalized raw-word sweep artifact.
pub const RAW_DECODE_SCHEMA_VERSION: u32 = 2;
/// Largest chunk retained by one finite-domain sweep.
pub const MAX_RAW_DECODE_CHUNK: usize = 1 << 16;
/// Maximum detailed panic samples retained in one result.
pub const MAX_RAW_DECODE_PANIC_SAMPLES: usize = 128;
/// Maximum disassembler-disagreement words retained in one result.
pub const MAX_RAW_DECODE_DISAGREEMENT_SAMPLES: usize = 128;

/// Interpreter decoder whose identity a replay must preserve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RawDecoder {
    /// PowerPC decoder.
    Ppu,
    /// Synergistic-processor decoder.
    Spu,
}

/// Inclusive-start, counted interval in the 32-bit instruction-word space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawDecodeDomain {
    /// First instruction word.
    pub first: u32,
    /// Number of consecutive words, including the first.
    pub count: u64,
}

/// Typed refusal to construct or finish a raw decoder sweep.
#[derive(Debug, thiserror::Error)]
pub enum RawDecodeError {
    /// Artifact JSON could not be decoded.
    #[error("raw decoder artifact JSON failed: {0}")]
    Json(#[from] serde_json::Error),
    /// Artifact uses an unsupported schema version.
    #[error("raw decoder schema version {found} is unsupported; expected {supported}")]
    Version {
        /// Artifact version.
        found: u32,
        /// Supported version.
        supported: u32,
    },
    /// Counts, completion status, or panic samples contradict the word domain.
    #[error("raw decoder artifact has inconsistent counts or panic samples")]
    InvalidArtifact,
    /// Empty or overflowing domain.
    #[error("raw decoder domain starting at 0x{first:08x} cannot hold {count} words")]
    Domain {
        /// First word.
        first: u32,
        /// Requested count.
        count: u64,
    },
    /// A full-domain shard index does not belong to its partition count.
    #[error("raw decoder shard {index} is invalid for {shards} shards")]
    Shard {
        /// Requested shard index.
        index: u32,
        /// Shard count.
        shards: u32,
    },
    /// Chunk bound is empty or exceeds the memory-limited maximum.
    #[error("raw decoder chunk size {requested} must be within 1..={MAX_RAW_DECODE_CHUNK}")]
    Chunk {
        /// Requested chunk length.
        requested: usize,
    },
    /// Cancellation offset exceeds the selected domain.
    #[error("raw decoder cancellation offset {offset} exceeds {count} words")]
    Cancellation {
        /// Requested offset.
        offset: u64,
        /// Selected domain size.
        count: u64,
    },
    /// Finite worker or sink failed.
    #[error("raw decoder finite sweep failed: {0}")]
    Sweep(#[from] FiniteSweepError<Infallible, Infallible>),
}

impl RawDecodeError {
    /// Distinguishes invalid caller settings from execution or artifact failures.
    pub const fn is_invalid_request(&self) -> bool {
        match self {
            Self::Domain { .. }
            | Self::Shard { .. }
            | Self::Chunk { .. }
            | Self::Cancellation { .. }
            | Self::Sweep(FiniteSweepError::ZeroWorkers) => true,
            Self::Json(_) | Self::Version { .. } | Self::InvalidArtifact | Self::Sweep(_) => false,
        }
    }
}

impl RawDecodeDomain {
    /// Returns the final word only when the interval fits the 32-bit space.
    pub fn word_at_last(self) -> Option<u32> {
        self.count
            .checked_sub(1)
            .and_then(|offset| u64::from(self.first).checked_add(offset))
            .and_then(|last| u32::try_from(last).ok())
    }
    /// Constructs a bounded interval without wrapping past the final word.
    ///
    /// # Errors
    ///
    /// Refuses an empty interval or an end beyond the 32-bit word space.
    pub fn new(first: u32, count: u64) -> Result<Self, RawDecodeError> {
        if count == 0
            || u64::from(first)
                .checked_add(count - 1)
                .is_none_or(|last| last > u64::from(u32::MAX))
        {
            return Err(RawDecodeError::Domain { first, count });
        }
        Ok(Self { first, count })
    }

    /// Selects one stable shard of the entire 32-bit word space.
    ///
    /// # Errors
    ///
    /// Refuses zero shards or an index outside the shard count.
    pub fn full_shard(index: u32, shards: u32) -> Result<Self, RawDecodeError> {
        if shards == 0 || index >= shards {
            return Err(RawDecodeError::Shard { index, shards });
        }
        let full = u64::from(u32::MAX) + 1;
        let base = full / u64::from(shards);
        let extra = full % u64::from(shards);
        let first = base * u64::from(index) + extra.min(u64::from(index));
        let count = base + u64::from(index < extra as u32);
        let first = u32::try_from(first).map_err(|_| RawDecodeError::Shard { index, shards })?;
        Self::new(first, count)
    }
}

/// Completion class carried in the offline artifact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RawDecodeStatus {
    /// Every selected word was classified.
    Complete,
    /// The caller stopped at a deterministic prefix boundary.
    Cancelled,
}

/// Normalized machine-readable result of a bounded or full decoder scan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawDecodeArtifact {
    /// Artifact schema version.
    pub schema_version: u32,
    /// Decoder used to classify the raw words.
    pub decoder: RawDecoder,
    /// Selected word interval.
    pub domain: RawDecodeDomain,
    /// Completion status, including explicit cancellation.
    pub status: RawDecodeStatus,
    /// Number of words classified before completion or cancellation.
    pub processed: u64,
    /// Successfully decoded words.
    pub accepted: u64,
    /// Decoder refusals.
    pub refused: u64,
    /// Decoder panics, including those not retained in the bounded sample.
    pub panics: u64,
    /// First bounded set of raw words and typed panic payloads.
    pub panic_samples: Vec<DecodePanic>,
    /// Decoded words whose disassembly names another mnemonic than the
    /// decoder's instruction. The SPU scan checks every word; the PPU
    /// scan has no disassembler check and counts none.
    pub disagreements: u64,
    /// The first disagreeing words, in word order.
    pub disagreement_samples: Vec<u32>,
}

impl RawDecodeArtifact {
    /// Parses a versioned result and validates its replay coordinates.
    ///
    /// # Errors
    ///
    /// Refuses malformed JSON, unsupported versions, or inconsistent counts.
    pub fn parse_json(json: &str) -> Result<Self, RawDecodeError> {
        let artifact: Self = serde_json::from_str(json)?;
        if artifact.schema_version != RAW_DECODE_SCHEMA_VERSION {
            return Err(RawDecodeError::Version {
                found: artifact.schema_version,
                supported: RAW_DECODE_SCHEMA_VERSION,
            });
        }
        RawDecodeDomain::new(artifact.domain.first, artifact.domain.count)?;
        let valid_status = match artifact.status {
            RawDecodeStatus::Complete => artifact.processed == artifact.domain.count,
            RawDecodeStatus::Cancelled => artifact.processed < artifact.domain.count,
        };
        if !valid_status || !artifact.counts_and_samples_consistent() {
            return Err(RawDecodeError::InvalidArtifact);
        }
        Ok(artifact)
    }

    /// Returns true when the counts and samples agree with the `processed`
    /// prefix of the domain.
    ///
    /// The rules are:
    ///
    /// - `accepted`, `refused` and `panics` add up to `processed`.
    /// - `disagreements` is not more than `accepted`.
    /// - Each sample list holds `min(count, cap)` words, in strictly
    ///   ascending order.
    /// - Each sample word is inside the first `processed` words of the
    ///   domain.
    pub(crate) fn counts_and_samples_consistent(&self) -> bool {
        let processed_word = |raw: u32| {
            u64::from(raw)
                .checked_sub(u64::from(self.domain.first))
                .is_some_and(|offset| offset < self.processed)
        };
        let covered = self
            .accepted
            .checked_add(self.refused)
            .and_then(|count| count.checked_add(self.panics));
        let valid_samples = self.panic_samples.len() as u64
            == self.panics.min(MAX_RAW_DECODE_PANIC_SAMPLES as u64)
            && self
                .panic_samples
                .windows(2)
                .all(|pair| pair[0].raw < pair[1].raw)
            && self
                .panic_samples
                .iter()
                .all(|sample| processed_word(sample.raw));
        let valid_disagreements = self.disagreements <= self.accepted
            && self.disagreement_samples.len() as u64
                == self
                    .disagreements
                    .min(MAX_RAW_DECODE_DISAGREEMENT_SAMPLES as u64)
            && self
                .disagreement_samples
                .windows(2)
                .all(|pair| pair[0] < pair[1])
            && self
                .disagreement_samples
                .iter()
                .all(|&raw| processed_word(raw));
        covered == Some(self.processed) && valid_samples && valid_disagreements
    }
    /// Reports whether the entire interval finished without a target panic
    /// or a disassembler disagreement.
    pub fn is_clean(&self) -> bool {
        self.status == RawDecodeStatus::Complete
            && self.panics == 0
            && self.disagreements == 0
            && self.processed == self.domain.count
            && self.accepted.checked_add(self.refused) == Some(self.domain.count)
    }

    /// Returns the raw word at one offset, for deterministic replay.
    pub fn word_at(&self, offset: u64) -> Option<u32> {
        (offset < self.domain.count)
            .then(|| u64::from(self.domain.first).checked_add(offset))
            .flatten()
            .and_then(|value| u32::try_from(value).ok())
    }
}

/// What a raw scan asks of the caller between its bounded batches.
pub trait RawScanHost {
    /// Whether the caller's deadline has passed. The scan asks before each
    /// batch.
    fn expired(&self) -> bool {
        false
    }

    /// A batch finished, leaving `processed` words scanned in all.
    fn scanned(&mut self, _processed: u64) {}
}

/// The host of a scan the caller neither times nor watches.
struct UnwatchedScan;

impl RawScanHost for UnwatchedScan {}

/// Scans bounded chunks without allocating the entire 32-bit word space.
///
/// # Errors
///
/// Refuses invalid bounds, invalid worker settings, or a finite sweep failure.
pub fn scan_raw_decoder(
    decoder: RawDecoder,
    domain: RawDecodeDomain,
    chunk_size: usize,
    workers: usize,
    cancel_after: Option<u64>,
) -> Result<RawDecodeArtifact, RawDecodeError> {
    scan_raw_decoder_with(
        decoder,
        domain,
        chunk_size,
        workers,
        cancel_after,
        &mut UnwatchedScan,
    )
}

/// [`scan_raw_decoder`] that asks `host` before each batch whether to go
/// on, and tells it after each how far the scan has got.
///
/// A scan the host stops short is [`RawDecodeStatus::Cancelled`], like
/// one `cancel_after` stops.
///
/// # Errors
///
/// Refuses invalid bounds, invalid worker settings, or a finite sweep failure.
pub fn scan_raw_decoder_with(
    decoder: RawDecoder,
    domain: RawDecodeDomain,
    chunk_size: usize,
    workers: usize,
    cancel_after: Option<u64>,
    host: &mut dyn RawScanHost,
) -> Result<RawDecodeArtifact, RawDecodeError> {
    RawDecodeDomain::new(domain.first, domain.count)?;
    if chunk_size == 0 || chunk_size > MAX_RAW_DECODE_CHUNK {
        return Err(RawDecodeError::Chunk {
            requested: chunk_size,
        });
    }
    if cancel_after.is_some_and(|offset| offset > domain.count) {
        return Err(RawDecodeError::Cancellation {
            offset: cancel_after.unwrap_or(0),
            count: domain.count,
        });
    }
    let limit = cancel_after.unwrap_or(domain.count);
    let mut artifact = RawDecodeArtifact {
        schema_version: RAW_DECODE_SCHEMA_VERSION,
        decoder,
        domain,
        status: RawDecodeStatus::Cancelled,
        processed: 0,
        accepted: 0,
        refused: 0,
        panics: 0,
        panic_samples: Vec::new(),
        disagreements: 0,
        disagreement_samples: Vec::new(),
    };
    if workers == 0 {
        return Err(RawDecodeError::Sweep(FiniteSweepError::ZeroWorkers));
    }
    while artifact.processed < limit {
        if host.expired() {
            break;
        }
        let remaining = limit - artifact.processed;
        let batch = remaining.min(chunk_size as u64) as usize;
        let start = u64::from(domain.first) + artifact.processed;
        let words = (0..batch)
            .map(|offset| (start + offset as u64) as u32)
            .collect::<Vec<_>>();
        let result = sweep_finite(
            &words,
            workers,
            None,
            |&raw| {
                // The SPU disassembler renders every word, and a decoded
                // word's text must name the decoder's instruction.
                let (accepted, agrees) = match decoder {
                    RawDecoder::Ppu => (cellgov_ppu::decode::decode(raw).is_ok(), true),
                    RawDecoder::Spu => (
                        cellgov_spu::decode::decode(raw).is_ok(),
                        cellgov_spu::disasm::agrees_with_decode(raw),
                    ),
                };
                Ok::<_, Infallible>(if accepted {
                    FiniteVerdict::Accepted(agrees)
                } else {
                    FiniteVerdict::Refused
                })
            },
            |case| {
                match case {
                    FiniteCase::Panicked { index, payload }
                        if artifact.panic_samples.len() < MAX_RAW_DECODE_PANIC_SAMPLES =>
                    {
                        artifact.panic_samples.push(DecodePanic {
                            raw: words[*index],
                            payload: payload.clone(),
                        });
                    }
                    FiniteCase::Accepted {
                        index,
                        value: false,
                    } => {
                        artifact.disagreements += 1;
                        if artifact.disagreement_samples.len() < MAX_RAW_DECODE_DISAGREEMENT_SAMPLES
                        {
                            artifact.disagreement_samples.push(words[*index]);
                        }
                    }
                    _ => {}
                }
                Ok::<_, Infallible>(())
            },
        )?;
        artifact.accepted += result.accepted;
        artifact.refused += result.refused;
        artifact.panics += result.panics;
        artifact.processed += result.total;
        host.scanned(artifact.processed);
    }
    if artifact.processed == domain.count {
        artifact.status = RawDecodeStatus::Complete;
    }
    Ok(artifact)
}

#[cfg(test)]
#[path = "tests/raw_decode_tests.rs"]
mod tests;
