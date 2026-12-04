//! The assertion that a microtest's CellGov run meets its reference,
//! over [`check_microtest_reference`], and the runner that sets up an
//! SPU microtest the way its reference run's PPU driver does.

use std::path::Path;

use cellgov_compare::reference_check::check_microtest_reference;
use cellgov_compare::{
    observe_with_determinism_check, AddressSpaceId, Observation, ObservedOutcome, RegionDescriptor,
};
use cellgov_core::Runtime;
use cellgov_event::UnitId;
use cellgov_testkit::fixtures::{ScenarioFixture, ScenarioFixtureBuilder};
use cellgov_time::Budget;

use crate::{loader, SpuExecutionUnit};

/// The result block address that each microtest's PPU driver passes to
/// its SPUs in $4.
pub(crate) const RESULT_EA: u64 = 0x1_0000;

/// Assert that `cellgov` matches the reference of microtest `name` in
/// memory. The failure names the reference that the run was held to.
#[track_caller]
pub(crate) fn assert_matches_reference(name: &str, cellgov: &Observation) {
    let suite = cellgov_micro_suite::micro_suite!();
    let dir = suite
        .test_dir(name)
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    let scenarios = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/scenario_observations");
    if let Err(e) =
        check_microtest_reference(name, &dir, &suite.profiles_path(), &scenarios, cellgov)
    {
        panic!("{e}");
    }
}

/// Run SPU microtest `probe` twice and assert that both runs complete
/// alike and that its result regions meet its reference.
///
/// The fixture has 0x2_0000 bytes of guest memory, `budget` per step
/// and `max_steps` steps. `setup` gets the probe's ELF and adds the
/// units and the seeded memory. Each region is a name, an offset from
/// [`RESULT_EA`] and a size.
#[track_caller]
pub(crate) fn run_spu_microtest(
    probe: &str,
    budget: u64,
    max_steps: usize,
    regions: &[(&str, u64, u64)],
    setup: impl Fn(ScenarioFixtureBuilder, Vec<u8>) -> ScenarioFixtureBuilder,
) {
    let elf = crate::tests::microtest_elf(probe);
    let factory = || {
        let builder = ScenarioFixture::builder()
            .memory_size(0x2_0000)
            .budget(Budget::new(budget))
            .max_steps(max_steps);
        setup(builder, elf.clone()).build()
    };
    let regions: Vec<RegionDescriptor> = regions
        .iter()
        .map(|&(name, offset, size)| RegionDescriptor {
            name: name.into(),
            space: AddressSpaceId::BOOT,
            addr: RESULT_EA + offset,
            size,
        })
        .collect();
    let observation = observe_with_determinism_check(factory, &regions)
        .unwrap_or_else(|e| panic!("{probe}: {e:?}"));
    assert_eq!(observation.outcome, ObservedOutcome::Completed, "{probe}");
    assert_matches_reference(probe, &observation);
}

/// An SPU of `elf` that enters `main` directly, past the C runtime. It
/// has the stack top in $1, [`RESULT_EA`] in $4, and then each of `regs`.
pub(crate) fn microtest_spu(id: UnitId, elf: &[u8], regs: &[(u8, u32)]) -> SpuExecutionUnit {
    let mut unit = SpuExecutionUnit::new(id);
    loader::load_spu_elf(elf, unit.state_mut()).unwrap();
    unit.state_mut().pc = 0x80;
    unit.state_mut().set_reg_word_splat(1, 0x3FFF0);
    unit.state_mut().set_reg_word_splat(4, RESULT_EA as u32);
    for &(reg, value) in regs {
        unit.state_mut().set_reg_word_splat(reg, value);
    }
    unit
}

/// The [`run_spu_microtest`] setup of one SPU with no other registers.
pub(crate) fn one_spu(builder: ScenarioFixtureBuilder, elf: Vec<u8>) -> ScenarioFixtureBuilder {
    builder.register(move |rt| {
        rt.register_unit_with(|id| microtest_spu(id, &elf, &[]));
    })
}

/// Register an inbound mailbox that holds `mail`, and then one SPU with
/// `regs`.
///
/// The mailbox comes first so that both get ID 0: the SPU rdch handler
/// looks up the mailbox by the unit ID.
pub(crate) fn register_spu_with_inbound_mail(
    rt: &mut Runtime,
    elf: &[u8],
    mail: &[u32],
    regs: &[(u8, u32)],
) {
    // SPU Read Inbound Mailbox depth = 4
    // [CBE-Handbook p:533 s:19.6 Table 19-15].
    let mbox_id = rt.mailbox_registry_mut().register(4);
    for &value in mail {
        rt.mailbox_registry_mut()
            .get_mut(mbox_id)
            .unwrap()
            .force_send(value);
    }
    rt.register_unit_with(|id| {
        assert_eq!(id.raw(), mbox_id.raw(), "mailbox/unit ID mismatch");
        microtest_spu(id, elf, regs)
    });
}

/// Register the two SPUs of one thread group in slots 0 and 1, as the
/// reference run's PPU driver creates them. Each SPU has its slot in $3
/// and then each of `regs`.
pub(crate) fn register_spu_group_pair(rt: &mut Runtime, elf: &[u8], regs: &[(u8, u32)]) {
    let units = [0u32, 1].map(|slot| {
        let mut slot_regs = vec![(3, slot)];
        slot_regs.extend_from_slice(regs);
        rt.register_unit_with(|id| microtest_spu(id, elf, &slot_regs))
    });
    let groups = rt.lv2_host_mut().thread_groups_mut();
    let group = groups.create(2).unwrap();
    for (slot, unit) in units.into_iter().enumerate() {
        groups.record_spu(unit, group, slot as u32).unwrap();
    }
}
