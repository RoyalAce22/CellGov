use cellgov_compare::{trace_identity, BootOverrides, ConsoleIdentityOverride, RunIdentity};
use cellgov_core::{Runtime, RuntimeMode};
use cellgov_event::UnitId;
use cellgov_lv1::{HypercallDisposition, HypercallRequest, SYNTHETIC_CONSOLE_IDENTITY};
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::call::{NET_CONTROL, OPEN_DEVICE};
use cellgov_time::{Budget, GuestTicks};

use super::build_runtime;
use crate::manifest::{CheckpointTrigger, Distribution, GameSource, TitleManifest};
use crate::prepare::params::BootParams;
use crate::prepare::types::TitleOptions;
use crate::prx::{HostLinkMaps, VerifiedFirmware};

const OVERRIDE: ConsoleIdentityOverride = ConsoleIdentityOverride {
    product_code: 0x84,
    product_sub_code: 8,
    mac_address: 0x0200_0000_00AB,
};

/// The runtime a boot builds for a title run under `identity`.
fn runtime_under(identity: &RunIdentity) -> Runtime {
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
    let title = TitleOptions {
        manifest: &manifest,
        elf_path: "EBOOT.ELF",
        elf_data: Vec::new(),
        authority_id: None,
        control_flags1: None,
        firmware_dir: None,
        composed_mounts: &[],
        eboot_dirs: &[],
        identity,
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
        pup_sha256: [0; 32],
    };
    build_runtime(
        GuestMemory::new(0x1000),
        &title,
        &crate::NullSink,
        &params,
        0x1_0000,
        Some(&fw),
        HostLinkMaps::default(),
    )
    .0
}

/// The hypercall `number` with `registers` as r3 onward.
fn call(number: u64, registers: &[u64]) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[..registers.len()].copy_from_slice(registers);
    HypercallRequest {
        unit: UnitId::new(0),
        number,
        inputs,
        pc: 0,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(0),
        time_base: 0,
    }
}

/// The MAC address in r4 of the `net_control` request 1 answer, after
/// the partition opens the network device.
fn served_mac(rt: &Runtime) -> u64 {
    let mut hv = rt.hypervisor().clone();
    for (number, registers) in [(OPEN_DEVICE, &[1, 0, 0][..]), (NET_CONTROL, &[1, 0, 1][..])] {
        let HypercallDisposition::Answered(answer) = hv.dispatch(&call(number, registers)) else {
            panic!("hypercall {number} is refused");
        };
        if number == NET_CONTROL {
            return answer.outputs().expect("an answer with r4 to r10")[0];
        }
    }
    unreachable!("the loop returns at net_control")
}

#[test]
fn the_console_identity_override_moves_the_run_identity_and_the_served_bytes_together() {
    let committed = RunIdentity::default();
    let overridden = RunIdentity {
        overrides: BootOverrides {
            console_identity: Some(OVERRIDE),
            ..BootOverrides::default()
        },
        ..RunIdentity::default()
    };
    let (committed_rt, overridden_rt) = (runtime_under(&committed), runtime_under(&overridden));

    assert_eq!(
        served_mac(&committed_rt),
        SYNTHETIC_CONSOLE_IDENTITY.mac_address
    );
    assert_eq!(served_mac(&overridden_rt), OVERRIDE.mac_address);
    assert_eq!(
        *overridden_rt.hypervisor().console_identity(),
        cellgov_lv1::ConsoleIdentity {
            product_code: OVERRIDE.product_code,
            product_sub_code: OVERRIDE.product_sub_code,
            mac_address: OVERRIDE.mac_address,
        }
    );

    let header = |rt: &Runtime| trace_identity(rt.trace().bytes()).expect("a trace header");
    assert_eq!(header(&committed_rt).overrides, 0);
    assert_eq!(
        header(&overridden_rt).overrides,
        overridden.overrides_fingerprint()
    );
    assert_ne!(overridden.overrides_fingerprint(), 0);
    let line = overridden.render_sentinel_line().unwrap();
    assert!(
        line.contains(r#""console_identity":"0x84,0x8,02:00:00:00:00:ab""#),
        "{line}"
    );
}
