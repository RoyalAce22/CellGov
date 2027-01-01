//! The guest address space, and the title ELF loaded into it.

use std::time::{Duration, Instant};

use cellgov_diag::{event, Level, Place};
use cellgov_ps3_abi::hw::address_space::{
    PS3_CHILD_STACKS_BASE, PS3_CHILD_STACKS_SIZE, PS3_IMAGE_PAGE_SIZE, PS3_PRIMARY_STACK_BASE,
    PS3_PRIMARY_STACK_SIZE, PS3_RSX_BASE, PS3_RSX_IOMAP_BASE, PS3_RSX_IOMAP_SIZE, PS3_RSX_SIZE,
    PS3_SPU_RESERVED_BASE, PS3_SPU_RESERVED_SIZE, PS3_USER_TEXT_FLOOR,
};

use super::types::{
    check_strict_reserved_vs_rsx_mirror, DiagnosticOptions, ExecutionOptions, TitleOptions,
};
use crate::env::EnvBoolError;
use crate::error::narrow_u32;
use crate::{BootError, Stream};

/// Why the guest address space or the title image in it could not be
/// built.
#[derive(Debug, thiserror::Error)]
pub enum ImageError {
    /// The title ELF's program headers do not parse.
    #[error("failed to parse ELF: {source}")]
    ParseElf {
        /// The loader's own account of the refusal.
        source: cellgov_ppu::loader::LoadError,
    },
    /// The title ELF does not load into the region built for it.
    #[error("failed to load ELF: {source}")]
    LoadElf {
        /// The loader's own account of the refusal.
        source: cellgov_ppu::loader::LoadError,
    },
    /// The main region's size overflows `usize`.
    #[error("required_size=0x{required_size:x} overflows usize")]
    SizeOverflow {
        /// Bytes the image's PT_LOADs need.
        required_size: usize,
    },
    /// The code floor rounded up to a 64 KiB page overflows `usize`.
    #[error("required_size=0x{required_size:x} + 0xFFFF overflows usize")]
    CodeFloorOverflow {
        /// Bytes the image's PT_LOADs need.
        required_size: usize,
    },
    /// The main region the image needs would overlap the RSX iomap
    /// region the title later writes through.
    #[error(
        "boot: required_size 0x{required_size:x} requires main mem_size 0x{mem_size:x} \
         which exceeds PS3_RSX_IOMAP_BASE 0x{iomap_base:x}"
    )]
    MainRegionOverlapsIomap {
        /// Bytes the image's PT_LOADs need.
        required_size: usize,
        /// The main region those bytes force.
        mem_size: usize,
        /// Where the RSX iomap region starts.
        iomap_base: u64,
    },
    /// The region list does not describe a valid address space.
    #[error("failed to build guest memory layout: {source}")]
    Layout {
        /// The address space's own account of the refusal.
        source: cellgov_mem::MemError,
    },
    /// A `CELLGOV_*` toggle this stage reads holds an unrecognized
    /// value.
    #[error("{0}")]
    EnvBool(#[from] EnvBoolError),
}

/// The title image resident in guest memory, and the floor later
/// stages place code above.
pub(super) struct LoadedImage {
    pub mem: cellgov_mem::GuestMemory,
    pub state: cellgov_ppu::state::PpuState,
    /// Guest address of the title's OPD entry descriptor.
    pub entry: u64,
    pub mem_size: usize,
    /// First 64 KiB page past the title image: the floor the HLE
    /// trampolines and the firmware set are placed from. The rest of the
    /// page of a read-only top segment is read-only, so no code goes in it.
    pub code_floor: u32,
    pub t_mem_alloc: Duration,
    pub t_elf_load: Duration,
}

/// Build the guest address space and load the title ELF into it.
///
/// The main region spans the user-memory region (`0x00010000`+) and
/// the EBOOT load region (`0x10000000`+) as one contiguous backing.
///
/// # Errors
///
/// The image does not parse or load, its size does not fit the fixed
/// layout, or `--strict-reserved` conflicts with the manifest.
pub(super) fn load_image(
    title: &TitleOptions<'_>,
    execution: &ExecutionOptions<'_>,
    diagnostics: &DiagnosticOptions<'_>,
    sink: &dyn crate::BootSink,
    elf_data: &[u8],
    t_start: Instant,
) -> Result<LoadedImage, BootError> {
    let required_size = cellgov_ppu::loader::required_memory_size(elf_data)
        .map_err(|source| ImageError::ParseElf { source })?;

    // 64KB alignment plus 2 MiB headroom for PRX.
    let min_for_kernel = 0x4000_0000usize;
    let game_size = required_size
        .checked_add(0xFFFF)
        .map(|v| v & !0xFFFF)
        .and_then(|v| v.checked_add(0x200000))
        .ok_or(ImageError::SizeOverflow { required_size })?;
    let mem_size = game_size.max(min_for_kernel);
    if crate::env::parse_bool("CELLGOV_BOOT_TRACE_MEM").map_err(ImageError::from)? {
        let sizes = event!(
            "memory_sizes",
            "boot: required_size=0x{required_size:x} game_size=0x{game_size:x} \
             floor=0x{floor:x} mem_size=0x{mem_size:x} ({gib:.2} GiB)",
            required_size,
            game_size,
            floor = min_for_kernel,
            mem_size,
            gib = mem_size as f64 / (1024.0 * 1024.0 * 1024.0),
        );
        sink.report(Stream::Warnings, Level::Debug, Place::START, sizes);
    }
    let mut state = cellgov_ppu::state::PpuState::new();
    check_strict_reserved_vs_rsx_mirror(execution.strict_reserved, title.manifest.rsx_mirror())?;
    let reserved_access = super::types::reserved_access(execution.strict_reserved);
    let rsx_access =
        super::types::rsx_access(execution.strict_reserved, title.manifest.rsx_mirror());
    if mem_size as u64 > PS3_RSX_IOMAP_BASE {
        return Err(ImageError::MainRegionOverlapsIomap {
            required_size,
            mem_size,
            iomap_base: PS3_RSX_IOMAP_BASE,
        }
        .into());
    }
    let mut mem = cellgov_mem::GuestMemory::from_regions(image_regions(
        mem_size,
        rsx_access,
        reserved_access,
    ))
    .map_err(|source| ImageError::Layout { source })?;

    let t_mem_alloc = t_start.elapsed();

    let load_result = cellgov_ppu::loader::load_ppu_elf(elf_data, &mut mem, &mut state)
        .map_err(|source| ImageError::LoadElf { source })?;
    let t_elf_load = t_start.elapsed();

    if diagnostics.prescan {
        emit_prescan_report(elf_data, title.elf_path, sink);
    }

    let code_floor = code_floor(required_size)?;

    Ok(LoadedImage {
        mem,
        state,
        entry: load_result.entry,
        mem_size,
        code_floor,
        t_mem_alloc,
        t_elf_load,
    })
}

/// The first [`PS3_IMAGE_PAGE_SIZE`] page at or past `required_size`, the
/// end of the image's highest PT_LOAD.
///
/// # Errors
///
/// The round-up overflows `usize`, or the floor does not fit a `u32`.
fn code_floor(required_size: usize) -> Result<u32, BootError> {
    let rounded = required_size
        .checked_next_multiple_of(PS3_IMAGE_PAGE_SIZE as usize)
        .ok_or(ImageError::CodeFloorOverflow { required_size })?;
    Ok(narrow_u32("code_floor", rounded as u64)?)
}

/// The regions of the guest address space, with `mem_size` bytes of main memory.
fn image_regions(
    mem_size: usize,
    rsx_access: cellgov_mem::RegionAccess,
    reserved_access: cellgov_mem::RegionAccess,
) -> Vec<cellgov_mem::Region> {
    vec![
        cellgov_mem::Region::new(0, mem_size, "main", cellgov_mem::PageSize::Page64K),
        cellgov_mem::Region::new(
            PS3_RSX_IOMAP_BASE,
            PS3_RSX_IOMAP_SIZE,
            "rsx_iomap",
            cellgov_mem::PageSize::Page64K,
        ),
        cellgov_mem::Region::new(
            PS3_PRIMARY_STACK_BASE,
            PS3_PRIMARY_STACK_SIZE,
            "stack",
            cellgov_mem::PageSize::Page4K,
        ),
        cellgov_mem::Region::new(
            PS3_CHILD_STACKS_BASE,
            PS3_CHILD_STACKS_SIZE,
            "child_stacks",
            cellgov_mem::PageSize::Page4K,
        ),
        // RSX local memory is caching-inhibited for a game process, in
        // every access mode: see `PS3_RSX_BASE`.
        cellgov_mem::Region::with_access(
            PS3_RSX_BASE,
            PS3_RSX_SIZE,
            "rsx",
            cellgov_mem::PageSize::Page64K,
            rsx_access,
        )
        .with_caching_inhibited(),
        // A Raw SPU's window, carved from this region, keeps its caching
        // attribute: see `PS3_SPU_RESERVED_BASE`.
        cellgov_mem::Region::with_access(
            PS3_SPU_RESERVED_BASE,
            PS3_SPU_RESERVED_SIZE,
            "spu_reserved",
            cellgov_mem::PageSize::Page64K,
            reserved_access,
        )
        .with_caching_inhibited(),
    ]
}

/// Unmap the memory below a process's text, restrict fetch to declared
/// code, and protect the declared read-only pages.
///
/// The boot calls this for the title's space, and the spawn loader
/// calls it for each child's space. Each caller runs it after every
/// writer of code, of memory below the text, or of a read-only page.
/// The console ends a process that does one of these:
/// - loads from 0x0 or 0x8000;
/// - calls into a page with no code: below the text, a stack, an
///   allocated page, or a data segment;
/// - stores to a read-only segment (`ppu_store_rodata`).
pub(super) fn fence_title_memory(mem: &mut cellgov_mem::GuestMemory) {
    mem.unmap_below(PS3_USER_TEXT_FLOOR);
    mem.restrict_fetch();
    mem.protect_read_only();
}

/// Walk the title ELF's executable PT_LOAD segments through the
/// PPU decoder and report the gaps. Firmware PRX text is out
/// of scope; gaps there surface at execution time.
fn emit_prescan_report(elf_data: &[u8], elf_path: &str, sink: &dyn crate::BootSink) {
    let (report, coverage) = match cellgov_ppu::prescan::scan_elf_text(elf_data) {
        Ok(pair) => pair,
        Err(e) => {
            sink.error(
                Place::START,
                event!(
                    "prescan_skipped",
                    "prescan: skipped, {error} in {elf}",
                    error = e.to_string(),
                    elf = elf_path.to_string(),
                ),
            );
            return;
        }
    };
    for event in crate::prescan_format::prescan_events(&report, &coverage, elf_path) {
        sink.report(Stream::Warnings, Level::Debug, Place::START, event);
    }
}

#[cfg(test)]
#[path = "tests/fence_tests.rs"]
mod fence_tests;

#[cfg(test)]
#[path = "tests/image_regions_tests.rs"]
mod image_regions_tests;

#[cfg(test)]
#[path = "tests/image_read_only_segment_tests.rs"]
mod image_read_only_segment_tests;
