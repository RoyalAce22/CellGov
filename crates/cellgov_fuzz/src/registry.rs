//! Shared PPU and SPU descriptor registries. Each registry is built on first
//! use to avoid rebuilding it for every replay or reduction step.

use std::sync::OnceLock;

use cellgov_ppu::instruction::fuzz::PpuGenerationDescriptor;
use cellgov_spu::fuzz::SpuGenerationDescriptor;

/// The PPU generation descriptors, built on first use.
///
/// A panic while building leaves the registry unbuilt, so the next call
/// builds again and meets the same panic at its own target boundary.
pub(crate) fn ppu_descriptors() -> Vec<PpuGenerationDescriptor> {
    static REGISTRY: OnceLock<Vec<PpuGenerationDescriptor>> = OnceLock::new();
    REGISTRY
        .get_or_init(cellgov_ppu::instruction::fuzz::generation_descriptors)
        .clone()
}

/// The SPU generation descriptors, built on first use.
///
/// A panic while building leaves the registry unbuilt, so the next call
/// builds again and meets the same panic at its own target boundary.
pub(crate) fn spu_descriptors() -> Vec<SpuGenerationDescriptor> {
    static REGISTRY: OnceLock<Vec<SpuGenerationDescriptor>> = OnceLock::new();
    REGISTRY
        .get_or_init(cellgov_spu::fuzz::generation_descriptors)
        .clone()
}

#[cfg(test)]
#[path = "tests/registry_tests.rs"]
mod tests;
