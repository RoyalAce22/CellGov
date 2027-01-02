//! The 32-bit word range that `dev fuzz raw` and `dev fuzz census` take.

use clap::Args;

use cellgov_fuzz::raw_decode::{RawDecodeDomain, RawDecodeError};

use super::error::FuzzCliError;
use crate::cli::parse::value;

/// Bounds of the 32-bit word range that a raw scan or census covers.
#[derive(Debug, Args)]
pub(crate) struct WordScopeArgs {
    /// First bounded word, in hexadecimal.
    #[arg(long, conflicts_with = "full", value_parser = value::hex_u32)]
    pub start: Option<u32>,
    /// Bounded word count.
    #[arg(long)]
    pub count: Option<u64>,
    /// Zero-based full-domain shard index.
    #[arg(long, conflicts_with = "count")]
    pub shard: Option<u32>,
    /// Number of full-domain shards.
    #[arg(long, conflicts_with = "count")]
    pub shards: Option<u32>,
}

impl WordScopeArgs {
    /// The selected word range: one shard of the whole space when `full` is
    /// set, else the bounded interval.
    ///
    /// The outer result refuses a flag the scope does not take. The inner
    /// result is the domain's own refusal, which each caller reports in
    /// its own terms.
    pub(super) fn domain(
        &self,
        full: bool,
    ) -> Result<Result<RawDecodeDomain, RawDecodeError>, FuzzCliError> {
        if full {
            if self.start.is_some() {
                return Err(FuzzCliError::Invalid("start is bounded-only"));
            }
            return Ok(RawDecodeDomain::full_shard(
                self.shard.unwrap_or(0),
                self.shards.unwrap_or(1),
            ));
        }
        if self.shard.is_some() || self.shards.is_some() {
            return Err(FuzzCliError::Invalid("shard is full-only"));
        }
        let count = self
            .count
            .ok_or(FuzzCliError::Invalid("count is required"))?;
        Ok(RawDecodeDomain::new(self.start.unwrap_or(0), count))
    }
}

#[cfg(test)]
#[path = "tests/word_scope_tests.rs"]
mod tests;
