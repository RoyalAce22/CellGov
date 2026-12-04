//! Checks that the PPU and SPU tests share: each ISA's named test calls one
//! of these with its own engine, so a failure still names the ISA.

use std::collections::BTreeSet;

use crate::campaign::{CampaignSchedule, CaseRange};
use crate::rng::Rng;
use crate::smoke::{SmokeCampaign, SmokeError, SMOKE_CAMPAIGNS};
use crate::spu_sweep::SweepCampaign;
use crate::{
    CheckIdentity, ConfigurationError, FuzzConfig, FuzzError, FuzzRun, FuzzTarget,
    GenerationStrategy, InstructionIdentity, RunOutcome,
};

/// An instruction engine's entry point with its default words.
pub(crate) type RunInstructions = fn(FuzzConfig) -> FuzzRun;

/// An instruction engine's entry point with substituted case words.
pub(crate) type RunInstructionsWith = fn(FuzzConfig, Option<&[u32]>) -> FuzzRun;

/// An instruction engine's per-case word draw.
pub(crate) type InstructionCaseWords = fn(FuzzConfig, u64) -> Result<Vec<u32>, FuzzError>;

fn schedule(count: u64) -> CampaignSchedule {
    CampaignSchedule {
        cases: CaseRange { first: 0, count },
        ..CampaignSchedule::default()
    }
}

/// Asserts that `word` replaces the generated word of every case, and that
/// the generator's own draw for those cases is not `word`'s kind alone.
pub(crate) fn assert_substituted_word_replaces_every_case(
    run: RunInstructions,
    run_with: RunInstructionsWith,
    word: u32,
    kind: InstructionIdentity,
) {
    let only = BTreeSet::from([kind]);
    let config = FuzzConfig {
        schedule: schedule(3),
        ..FuzzConfig::default()
    };
    let control = run(config);
    assert_eq!(control.report.cases, 3);
    assert_ne!(control.report.instruction_kinds, only);

    let substituted = run_with(config, Some(&[word]));

    assert_eq!(substituted.report.cases, 3);
    assert_eq!(substituted.report.instruction_kinds, only);
}

/// Asserts that a raw-word case is the generator's draw and that every
/// structured case is one word that `decodes` accepts.
pub(crate) fn assert_raw_case_words_draw_and_structured_words_decode(
    case_words: InstructionCaseWords,
    decodes: fn(u32) -> bool,
) {
    let raw = FuzzConfig {
        strategy: GenerationStrategy::RawWords,
        ..FuzzConfig::default()
    };
    for case in [0u64, 1, 4_095] {
        let mut rng = Rng::for_case(raw.campaign_version, raw.seed, case);
        assert_eq!(
            case_words(raw, case).expect("raw case words"),
            vec![rng.next_u32()],
            "case {case}"
        );
    }

    let structured = FuzzConfig {
        strategy: GenerationStrategy::Structured,
        ..FuzzConfig::default()
    };
    for case in 0..64u64 {
        let words = case_words(structured, case).expect("structured case words");
        assert_eq!(words.len(), 1, "case {case}");
        assert!(decodes(words[0]), "case {case} word {:#010x}", words[0]);
    }
}

/// Asserts that a campaign of zero cases is a typed configuration refusal
/// that runs no case.
pub(crate) fn assert_zero_case_campaign_refused(run: RunInstructions) {
    let refused = run(FuzzConfig {
        schedule: schedule(0),
        ..FuzzConfig::default()
    });

    assert!(matches!(
        refused.outcome,
        RunOutcome::HarnessFailure(FuzzError::Configuration(ConfigurationError::ZeroIterations))
    ));
    assert_eq!(refused.report.cases, 0);
}

/// Asserts that `sweep` runs each of `targets` with each strategy once, at
/// `cases_per_kind` cases for each of `registry` kinds, and at ten times its
/// smoke budget or more with a different seed.
pub(crate) fn assert_sweep_covers(
    sweep: &[SweepCampaign],
    targets: [FuzzTarget; 2],
    registry: u64,
) {
    let pairs = sweep
        .iter()
        .map(|campaign| (campaign.target, campaign.strategy))
        .collect::<BTreeSet<_>>();
    assert_eq!(pairs.len(), sweep.len());
    for target in targets {
        for strategy in [GenerationStrategy::Structured, GenerationStrategy::RawWords] {
            assert!(
                pairs.contains(&(target, strategy)),
                "{target:?} {strategy:?}"
            );
        }
    }
    for campaign in sweep {
        let config = campaign.config();
        config
            .validate_for_target(campaign.target)
            .unwrap_or_else(|error| panic!("{}: {error}", campaign.name));
        assert_eq!(
            config.schedule.cases.count,
            registry * campaign.cases_per_kind
        );
        let smoke = campaign.smoke().expect("every sweep has a smoke campaign");
        assert_ne!(campaign.seed, smoke.seed, "{}", campaign.name);
        assert!(
            campaign.cases() >= 10 * smoke.cases,
            "{}: a sweep runs ten times its smoke budget or more",
            campaign.name
        );
    }
}

/// Returns the smoke campaign called `name`.
pub(crate) fn smoke_campaign(name: &str) -> SmokeCampaign {
    *SMOKE_CAMPAIGNS
        .iter()
        .find(|campaign| campaign.name == name)
        .unwrap_or_else(|| panic!("the smoke set has {name}"))
}

/// Asserts that the structured instruction campaign `name` reaches its
/// floor, and fails it in each of these cases:
///
/// - One kind does not run, so the run is under `registry_kinds`.
/// - The run also has `foreign`, a kind of the other ISA.
/// - The run does not execute `dropped`, one of the `declared` relations.
pub(crate) fn assert_structured_floor(
    name: &str,
    declared: &BTreeSet<CheckIdentity>,
    registry_kinds: u64,
    foreign: InstructionIdentity,
    dropped: CheckIdentity,
) {
    assert!(declared.contains(&dropped), "{name}: {dropped:?}");
    let campaign = smoke_campaign(name);
    let mut report = campaign.run().report;
    campaign
        .check_coverage(&report)
        .unwrap_or_else(|error| panic!("{error}"));
    // A kind no case runs is under the floor: a kind the registry gains
    // fails the set until a case reaches it.
    let kind = *report.instruction_kinds.first().expect("a kind ran");
    report.instruction_kinds.remove(&kind);
    assert!(
        matches!(
            campaign.check_coverage(&report),
            Err(SmokeError::Vacuous {
                metric: "instruction_kinds",
                found,
                floor,
                ..
            }) if found + 1 == floor && floor == registry_kinds
        ),
        "{name}: one kind removed"
    );
    // A kind outside the registry does not count toward the registry's kinds.
    report.instruction_kinds.insert(foreign);
    assert!(
        matches!(
            campaign.check_coverage(&report),
            Err(SmokeError::Vacuous {
                metric: "instruction_kinds",
                ..
            })
        ),
        "{name}: {foreign:?} in place of a registry kind"
    );
    report.instruction_kinds.insert(kind);
    report.metamorphic_executions.remove(&dropped);
    let relations = declared.len() as u64;
    assert!(
        matches!(
            campaign.check_coverage(&report),
            Err(SmokeError::Vacuous {
                metric: "instruction_relations",
                found,
                floor,
                ..
            }) if found + 1 == relations && floor == relations
        ),
        "{name}: {dropped:?} removed"
    );
    // A relation the run records with a zero count did not execute.
    report.metamorphic_executions.insert(dropped, 0);
    assert!(
        matches!(
            campaign.check_coverage(&report),
            Err(SmokeError::Vacuous {
                metric: "instruction_relations",
                found,
                floor,
                ..
            }) if found + 1 == relations && floor == relations
        ),
        "{name}: {dropped:?} counted zero"
    );
}
