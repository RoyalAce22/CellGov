//! Classifies guest `sc` instructions for dispatch.

use cellgov_ps3_abi::lv2::namespace::SyscallNamespace;

/// Dispatch hint produced by [`classify`] for a guest `sc` instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SyscallClassification {
    /// Routes to the LV2 syscall table.
    Lv2 {
        /// LV2 syscall number from `r11`.
        number: u64,
    },
    /// Identifies a number outside the LV2 table and CellGov's unresolved-import range.
    NoSuchSyscall {
        /// Raw `r11` at or past the LV2 table boundary.
        r11: u64,
    },
    /// Routes to the unresolved-import diagnostic dispatch.
    UnresolvedImport {
        /// Zero-based offset in the unresolved-import namespace. The NID is in `r4`.
        index: u32,
    },
    /// Indicates that the classifier received a nonzero LEV.
    /// The runtime sends guest `sc` with LEV = 1 directly to the hypervisor.
    ///
    /// [PPC-Book3 p:12 s:2.3.1] LEV = 1 invokes the hypervisor. The architecture
    /// treats invocation from problem state as a programming error and reserves higher LEV values.
    Hypercall {
        /// LEV operand from the `sc` instruction.
        lev: u8,
        /// Raw `r11` preserved for diagnostics.
        r11: u64,
    },
}

/// Classifies nonzero LEV as [`SyscallClassification::Hypercall`] without decoding `r11`.
#[inline]
pub const fn classify(lev: u8, r11: u64) -> SyscallClassification {
    if lev != 0 {
        return SyscallClassification::Hypercall { lev, r11 };
    }
    match SyscallNamespace::of(r11) {
        Some(SyscallNamespace::Lv2) => SyscallClassification::Lv2 { number: r11 },
        Some(SyscallNamespace::InvalidLv2) | None => SyscallClassification::NoSuchSyscall { r11 },
        Some(SyscallNamespace::UnresolvedImport) => {
            let (start, _) = SyscallNamespace::UnresolvedImport.range();
            SyscallClassification::UnresolvedImport {
                index: (r11 - start) as u32,
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/syscall_classification_tests.rs"]
mod tests;
