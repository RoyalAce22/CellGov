//! A kernel run with a storage read whose sectors a source gives or cannot
//! give.

use std::sync::Arc;

use cellgov_lv1::{
    MissingSectors, SectorBytes, SectorSource, SectorSourceError, StorageChange, StorageRequest,
    StorageRequestKind,
};
use cellgov_time::GuestTicks;

use super::super::from_entry::{run_started_kernel, start_kernel};
use super::super::{run_kernel_with_services, KernelServices};
use super::*;

/// The source of region 2 of the flash device in a run, if it has one.
type Source = Option<Arc<dyn SectorSource>>;

/// The run of a kernel that spins while the flash device has a read of the
/// first sector of region 2, with `source` for that region.
fn run_with_read(source: Source) -> super::super::KernelRun {
    let (mut rt, threads) = start_kernel(&kernel_elf(&[B_SELF]), "4.93", 50).unwrap();
    let request = StorageRequest {
        kind: StorageRequestKind::Read,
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
    run_started_kernel(&mut rt, "4.93", threads)
}

#[test]
fn a_run_names_the_region_of_a_storage_read_only_when_no_source_serves_it() {
    let (device, region) = (4, 2);
    let rows: [(Source, Option<MissingSectors>); 3] = [
        (None, Some(MissingSectors::NoSource { device, region })),
        (
            Some(Arc::new(SectorBytes(Vec::new()))),
            Some(MissingSectors::Source {
                device,
                region,
                source: SectorSourceError::PastEnd { sector: 0 },
            }),
        ),
        (Some(Arc::new(SectorBytes(vec![0x5A; 512]))), None),
    ];
    for (source, missing) in rows {
        let identities: Vec<_> = source
            .iter()
            .map(|source| (device, region, source.identity()))
            .collect();
        let run = run_with_read(source);
        assert_eq!(run.sector_identities, identities);
        let refused = matches!(
            run.stop,
            KernelRunStop::Refused(HypercallRefusal::UnmodelledInput { number: 245, .. })
        );
        assert_eq!(refused, missing.is_some(), "{:?}", run.stop);
        assert_eq!(run.stop == KernelRunStop::StepCap, missing.is_none());
        assert_eq!(run.missing_sectors, missing);
    }
}

#[test]
fn a_run_with_a_dev_flash_tree_reads_region_2_of_the_flash_device_from_it() {
    let source = Arc::new(SectorBytes(vec![0; 512]));
    let elf = kernel_elf(&[B_SELF]);
    let services = KernelServices {
        dev_flash: Some(source.clone()),
        ..KernelServices::default()
    };
    let run = run_kernel_with_services(&elf, "4.93", 50, &services).unwrap();
    assert_eq!(run.sector_identities, [(4, 2, source.identity())]);
    assert_eq!(run.segment_service, None);
}
