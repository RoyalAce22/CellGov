//! A kernel run with a storage read whose sectors a source gives or cannot
//! give.

use std::sync::Arc;

use cellgov_lv1::{
    MissingSectors, SectorBytes, SectorSource, SectorSourceError, StorageChange, StorageRequest,
    StorageRequestKind,
};
use cellgov_time::GuestTicks;

use super::super::from_entry::{run_started_kernel, start_kernel};
use super::super::{run_kernel_with_services, FlashVolume, KernelServices};
use super::*;

/// The run of a kernel that spins while a storage device has a read of the
/// first sector of `region`, with the parts of `services`.
fn run_with_read(
    (device, region): (u64, u64),
    services: &KernelServices,
) -> super::super::KernelRun {
    let (mut rt, threads) = start_kernel(&kernel_elf(&[B_SELF]), "4.93", 50).unwrap();
    let request = StorageRequest {
        kind: StorageRequestKind::Read,
        device,
        tag: 0,
        region,
        start: 0,
        count: 1,
        // The kernel sets flag bit 2 for the flash device only.
        flags: if device == 4 { 4 } else { 0 },
        buffer: 0x9_0000,
        due: GuestTicks::new(1),
        completion: None,
        caller: UnitId::new(0),
        pc: ENTRY,
    };
    rt.apply_hypervisor_change_unchecked(StorageChange::DeviceRequested(request).into());
    services.install(&mut rt);
    run_started_kernel(&mut rt, "4.93", threads)
}

fn dev_flash(source: Arc<dyn SectorSource>) -> KernelServices {
    KernelServices {
        dev_flash: Some(source),
        ..KernelServices::default()
    }
}

fn dev_flash2(source: Arc<dyn SectorSource>) -> KernelServices {
    KernelServices {
        dev_flash2: Some(source),
        ..KernelServices::default()
    }
}

fn dev_flash3(source: Arc<dyn SectorSource>) -> KernelServices {
    KernelServices {
        dev_flash3: Some(source),
        ..KernelServices::default()
    }
}

#[test]
fn a_run_names_the_region_of_a_storage_read_only_when_no_source_serves_it() {
    let sector: Arc<dyn SectorSource> = Arc::new(SectorBytes(vec![0x5A; 512]));
    let nothing: Arc<dyn SectorSource> = Arc::new(SectorBytes(Vec::new()));
    let volume: Arc<dyn SectorSource> = Arc::new(FlashVolume::empty_dev_flash2());
    let no_source = |device, region| Some(MissingSectors::NoSource { device, region });
    let past_end = |device, region| {
        Some(MissingSectors::Source {
            device,
            region,
            source: SectorSourceError::PastEnd { sector: 0 },
        })
    };
    // The device and the region of the read, the parts of the run, each region
    // with a source and its identity, and the reason for no sectors.
    let rows = [
        ((4, 2), KernelServices::default(), vec![], no_source(4, 2)),
        (
            (4, 2),
            dev_flash(nothing.clone()),
            vec![(4, 2, nothing.identity())],
            past_end(4, 2),
        ),
        (
            (4, 2),
            dev_flash(sector.clone()),
            vec![(4, 2, sector.identity())],
            None,
        ),
        (
            (4, 2),
            dev_flash2(volume.clone()),
            vec![(4, 3, volume.identity())],
            no_source(4, 2),
        ),
        ((4, 3), KernelServices::default(), vec![], no_source(4, 3)),
        (
            (4, 3),
            dev_flash(sector.clone()),
            vec![(4, 2, sector.identity())],
            no_source(4, 3),
        ),
        (
            (4, 3),
            dev_flash2(volume.clone()),
            vec![(4, 3, volume.identity())],
            None,
        ),
        (
            (4, 4),
            dev_flash2(volume.clone()),
            vec![(4, 3, volume.identity())],
            no_source(4, 4),
        ),
        (
            (4, 4),
            dev_flash3(sector.clone()),
            vec![(4, 4, sector.identity())],
            None,
        ),
        (
            (3, 1),
            dev_flash(sector.clone()),
            vec![(4, 2, sector.identity())],
            no_source(3, 1),
        ),
        (
            (3, 1),
            KernelServices {
                dev_hdd0: Some(sector.clone()),
                ..KernelServices::default()
            },
            vec![(3, 1, sector.identity())],
            None,
        ),
        (
            (3, 2),
            KernelServices {
                dev_hdd0: Some(sector.clone()),
                ..KernelServices::default()
            },
            vec![(3, 1, sector.identity())],
            no_source(3, 2),
        ),
        (
            (3, 2),
            KernelServices {
                dev_hdd1: Some(sector.clone()),
                ..KernelServices::default()
            },
            vec![(3, 2, sector.identity())],
            None,
        ),
        (
            (4, 4),
            KernelServices {
                dev_flash: Some(nothing.clone()),
                dev_flash2: Some(volume.clone()),
                dev_flash3: Some(sector.clone()),
                ..KernelServices::default()
            },
            vec![
                (4, 2, nothing.identity()),
                (4, 3, volume.identity()),
                (4, 4, sector.identity()),
            ],
            None,
        ),
    ];
    for (row, (region, services, identities, missing)) in rows.into_iter().enumerate() {
        let run = run_with_read(region, &services);
        assert_eq!(run.sector_identities, identities, "row {row}");
        let refused = matches!(
            run.stop,
            KernelRunStop::Refused(HypercallRefusal::UnmodelledInput { number: 245, .. })
        );
        assert_eq!(refused, missing.is_some(), "row {row}: {:?}", run.stop);
        assert_eq!(
            run.stop == KernelRunStop::StepCap,
            missing.is_none(),
            "row {row}"
        );
        assert_eq!(run.missing_sectors, missing, "row {row}");
    }
}

#[test]
fn a_run_gives_region_2_of_the_flash_device_the_dev_flash_source() {
    let source = Arc::new(SectorBytes(vec![0; 512]));
    let elf = kernel_elf(&[B_SELF]);
    let services = dev_flash(source.clone());
    let run = run_kernel_with_services(&elf, "4.93", 50, &services).unwrap();
    assert_eq!(run.sector_identities, [(4, 2, source.identity())]);
    assert_eq!(run.segment_service, None);
}
