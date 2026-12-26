//! A kernel run with a storage read whose sectors a source gives or cannot
//! give.

use std::sync::Arc;

use cellgov_lv1::{
    MissingSectors, SectorBytes, SectorSource, SectorSourceError, StorageChange, StorageRequest,
};
use cellgov_time::GuestTicks;

use super::super::from_entry::{run_started_kernel, start_kernel};
use super::*;

/// The run of a kernel that spins while the flash device has a read of the
/// first sector of region 2, with `source` for that region.
fn run_with_read(source: Option<Arc<dyn SectorSource>>) -> super::super::KernelRun {
    let (mut rt, threads) = start_kernel(&kernel_elf(&[B_SELF]), "4.93", 50).unwrap();
    let request = StorageRequest {
        device: 4,
        tag: 0,
        region: 2,
        start: 0,
        count: 1,
        flags: 4,
        buffer: 0x9_0000,
        due: GuestTicks::new(1),
        completion: None,
        caller: UnitId::new(0),
        pc: ENTRY,
    };
    rt.apply_hypervisor_change_unchecked(StorageChange::DeviceRequested(request).into());
    if let Some(source) = source {
        rt.set_sector_source(4, 2, source);
    }
    run_started_kernel(rt, "4.93", threads)
}

#[test]
fn a_run_that_no_source_can_serve_names_the_region_of_the_refused_read() {
    let (device, region) = (4, 2);
    let rows: [(Option<Arc<dyn SectorSource>>, MissingSectors); 2] = [
        (None, MissingSectors::NoSource { device, region }),
        (
            Some(Arc::new(SectorBytes(Vec::new()))),
            MissingSectors::Source {
                device,
                region,
                source: SectorSourceError::PastEnd { sector: 0 },
            },
        ),
    ];
    for (source, missing) in rows {
        let run = run_with_read(source);
        assert!(
            matches!(
                run.stop,
                KernelRunStop::Refused(HypercallRefusal::UnmodelledInput { number: 245, .. })
            ),
            "{:?}",
            run.stop
        );
        assert_eq!(run.missing_sectors, Some(missing));
    }
}

#[test]
fn a_run_with_no_refused_storage_read_names_no_region() {
    let run = run_kernel_from_entry(&kernel_elf(&[B_SELF]), "4.93", 50).unwrap();
    assert_eq!(run.stop, KernelRunStop::StepCap);
    assert_eq!(run.missing_sectors, None);
}
