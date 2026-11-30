//! The run's verified firmware sets the version that the hypervisor
//! answers for and the PUP identity that the LV2 host records.

use cellgov_core::Runtime;
use cellgov_mem::GuestMemory;
use cellgov_time::Budget;

use super::bind_verified_firmware;
use crate::prx::VerifiedFirmware;

fn runtime() -> Runtime {
    Runtime::new(GuestMemory::new(0x1000), Budget::new(1), 1)
}

#[test]
fn a_verified_firmware_gives_the_hypervisor_its_version() {
    let mut rt = runtime();
    let fw = VerifiedFirmware {
        image_version: "0x0004009300000000".to_string(),
        version: "4.93".to_string(),
        pup_sha256: [0; 32],
    };
    bind_verified_firmware(&mut rt, Some(&fw));
    assert_eq!(rt.hypervisor().firmware(), Some("4.93"));
}

#[test]
fn a_run_with_no_verified_firmware_gives_the_hypervisor_none() {
    let mut rt = runtime();
    bind_verified_firmware(&mut rt, None);
    assert_eq!(rt.hypervisor().firmware(), None);
}

#[test]
fn a_verified_firmware_gives_the_lv2_host_its_pup_identity() {
    let mut rt = runtime();
    let fw = VerifiedFirmware {
        image_version: "0x0004009300000000".to_string(),
        version: "4.93".to_string(),
        pup_sha256: [0x5A; 32],
    };
    bind_verified_firmware(&mut rt, Some(&fw));
    let id = rt
        .lv2_host()
        .firmware_identity()
        .expect("the LV2 host records the verified identity");
    assert_eq!(id.pup_sha256_bytes, [0x5A; 32]);
    assert_eq!(
        id.image_version_hash,
        cellgov_mem::lanes::object_digest(fw.image_version.as_bytes())
    );
}

#[test]
fn a_run_with_no_verified_firmware_leaves_the_lv2_host_no_identity() {
    let mut rt = runtime();
    bind_verified_firmware(&mut rt, None);
    assert!(rt.lv2_host().firmware_identity().is_none());
}

#[test]
fn building_the_runtime_binds_the_verified_firmware() {
    use super::build_runtime;
    use crate::manifest::{CheckpointTrigger, Distribution, GameSource, TitleManifest};
    use crate::prepare::params::BootParams;
    use crate::prepare::types::TitleOptions;
    use crate::prx::HostLinkMaps;
    use cellgov_core::RuntimeMode;

    let manifest = TitleManifest {
        content_id: "CG_TEST".to_string(),
        short_name: "test".to_string(),
        display_name: "test".to_string(),
        eboot_candidates: vec!["EBOOT.BIN".to_string()],
        year: 2007,
        developer: "test-developer".to_string(),
        engine: "test-engine".to_string(),
        distribution: Distribution::PsnHdd,
        rap_filename: None,
        bench_max_steps: None,
        system_ver: None,
        checkpoint: CheckpointTrigger::ProcessExit,
        source: GameSource::Hdd,
        rsx_mirror: false,
        rsx_consume: false,
        content: None,
        mounts: Vec::new(),
        matrix: Vec::new(),
    };
    let identity = cellgov_compare::RunIdentity::default();
    let title = TitleOptions {
        manifest: &manifest,
        elf_path: "EBOOT.ELF",
        elf_data: Vec::new(),
        authority_id: None,
        control_flags1: None,
        firmware_dir: None,
        composed_mounts: &[],
        eboot_dirs: &[],
        identity: &identity,
    };
    let params = BootParams {
        tls_info: None,
        proc_param: None,
        malloc_pagesize: 0x10_0000,
        mode: RuntimeMode::FaultDriven,
        step_budget: Budget::new(1),
        adjusted_max_steps: 1,
        primary_prio: 1001,
        primary_stack_size: 0x1_0000,
        primary_stack_base: 0,
    };
    let fw = VerifiedFirmware {
        image_version: "0x0004009300000000".to_string(),
        version: "4.93".to_string(),
        pup_sha256: [0x5A; 32],
    };

    let (bound, _) = build_runtime(
        GuestMemory::new(0x1000),
        &title,
        &crate::NullSink,
        &params,
        0x1_0000,
        Some(&fw),
        HostLinkMaps::default(),
    );
    let (unbound, _) = build_runtime(
        GuestMemory::new(0x1000),
        &title,
        &crate::NullSink,
        &params,
        0x1_0000,
        None,
        HostLinkMaps::default(),
    );

    assert_eq!(bound.hypervisor().firmware(), Some("4.93"));
    assert!(bound.lv2_host().firmware_identity().is_some());
    assert_eq!(unbound.hypervisor().firmware(), None);
    assert!(unbound.lv2_host().firmware_identity().is_none());
}
