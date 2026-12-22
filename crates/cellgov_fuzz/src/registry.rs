//! Shared PPU and SPU descriptor registries. Each registry builds on first use so replays and reduction steps can reuse it.

use std::sync::OnceLock;

use cellgov_ppu::instruction::fuzz::PpuGenerationDescriptor;
use cellgov_spu::fuzz::SpuGenerationDescriptor;

/// The PPU generation descriptors, built on first use.
///
/// # Panics
///
/// If descriptor construction panics, the registry stays empty. The next call retries construction.
pub(crate) fn ppu_descriptors() -> Vec<PpuGenerationDescriptor> {
    static REGISTRY: OnceLock<Vec<PpuGenerationDescriptor>> = OnceLock::new();
    REGISTRY
        .get_or_init(cellgov_ppu::instruction::fuzz::generation_descriptors)
        .clone()
}

/// The SPU generation descriptors, built on first use.
///
/// # Panics
///
/// Uses the same panic and retry rules as [`ppu_descriptors`].
pub(crate) fn spu_descriptors() -> Vec<SpuGenerationDescriptor> {
    static REGISTRY: OnceLock<Vec<SpuGenerationDescriptor>> = OnceLock::new();
    REGISTRY
        .get_or_init(cellgov_spu::fuzz::generation_descriptors)
        .clone()
}

#[cfg(test)]
#[path = "tests/registry_tests.rs"]
mod tests;
