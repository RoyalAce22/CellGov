//! The storage of CellGov's hypervisor in the real address space of a
//! kernel run.

use cellgov_lv1::SHADOW_STORAGE_BASE;

use super::*;

/// The real address space of a 4.93 kernel run, before the kernel's
/// segments.
fn memory() -> GuestMemory {
    let rm_size = real_mode_size("4.93").expect("the 4.93 real mode size");
    real_mode_memory(rm_size, "4.93").expect("the 4.93 real address space")
}

#[test]
fn the_kernel_runs_real_address_space_holds_the_shadow_page_storage() {
    let mem = memory();
    let storage = shadow_storage();
    let holders: Vec<_> = mem
        .regions()
        .filter(|r| r.base() == SHADOW_STORAGE_BASE)
        .map(|r| (r.size(), r.label()))
        .collect();
    assert_eq!(holders, vec![(storage.size(), storage.label())]);
}

#[test]
fn the_kernel_runs_real_address_space_holds_a_physical_spus_area() {
    // The area of SPE 6 of the chip [CBE-Handbook p:122 s:5.1]: its local
    // store is a region, and the problem state area starts with the
    // Multisource Synchronization register, which the run does not model
    // [CBEA p:105 s:8.8.1].
    let mem = memory();
    assert!(mem
        .regions()
        .any(|r| (r.base(), r.size()) == (0x200_0030_0000, 0x4_0000)));
    let starts: Vec<_> = mem.unmodelled_spans().iter().map(|span| span.0).collect();
    assert!(starts.contains(&0x200_0034_0000), "{starts:x?}");
}

#[test]
fn each_shadow_page_of_the_kernel_runs_real_address_space_reads_zero() {
    let mem = memory();
    let size = shadow_storage().size();
    let range = ByteRange::new(GuestAddr::new(SHADOW_STORAGE_BASE), size).expect("range");
    let bytes = mem.read(range).expect("the shadow page storage reads");
    assert_eq!(bytes.len() as u64, size);
    assert!(bytes.iter().all(|&b| b == 0));
}
