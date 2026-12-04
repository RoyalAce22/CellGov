//! The PPU sequence engine: a bounded program per case, replayed from a
//! generated word list to find nondeterministic outcomes.

use std::cell::Cell;
use std::collections::BTreeSet;

use cellgov_effects::Effect;

use super::assess::assess_sequence_case;
use cellgov_ppu::instruction::fuzz::PpuGenerationDescriptor;
use cellgov_ppu::state::PpuState;

use super::execute::{
    ppu_observation, ppu_sequence_changed, ppu_sequence_replay_asymmetry, run_sequence_tracked,
    ObservedSequenceRun, PpuTerminalObservation,
};
use super::generate::{
    case_descriptors, state_aware_state_for_sequence, structured_sequence, GeneratedSequence,
    DATA_LEN,
};
use crate::boundary::call_target;
use crate::case::{CaseAssessment, CaseEligibility};
use crate::engine::{guarded_run, load_descriptors};
use crate::error::{FuzzError, InvariantError};
use crate::registry::ppu_descriptors;
use crate::report::{
    CheckIdentity, DivergenceClass, FindingKind, FuzzReport, FuzzRun, FuzzTarget,
    SemanticFingerprint,
};
use crate::retention::CrossReferenceAsymmetry;
use crate::rng::{Rng, WordGenerationFailure};
use crate::seeded;
use crate::{FuzzConfig, GenerationStrategy};

/// Replays PPU instruction sequences to find nondeterministic outcomes.
pub fn run_sequences(config: FuzzConfig) -> FuzzRun {
    run_sequences_with(config, None)
}

/// Runs the sequence engine; `words` replaces every case's generated words.
pub(crate) fn run_sequences_with(config: FuzzConfig, words: Option<&[u32]>) -> FuzzRun {
    guarded_run(FuzzTarget::PpuSequence, config, |report| {
        run_sequences_inner(config, report, words)
    })
}

/// Generator words for one sequence case, before any check runs.
pub(crate) fn sequence_case_words(
    config: FuzzConfig,
    case_index: u64,
) -> Result<Vec<u32>, FuzzError> {
    config.validate(Some(crate::MAX_SEQUENCE_WORDS))?;
    let descriptors = case_descriptors(config)?;
    let mut rng = Rng::for_case(config.campaign_version, config.seed, case_index);
    let generated =
        generate_sequence(config, &descriptors, &mut rng).map_err(|failure| match failure {
            WordGenerationFailure::DecoderPanic(_, _) => {
                FuzzError::from(InvariantError::UnexpectedPanic {
                    stage: "PPU case generation",
                })
            }
            WordGenerationFailure::Exhausted(error) => error.into(),
        })?;
    Ok(generated.words)
}

/// The case's generated words: a structured program from `descriptors`,
/// or decoder-accepted raw words. A generator panic is a decoder panic
/// at word 0.
fn generate_sequence(
    config: FuzzConfig,
    descriptors: &[PpuGenerationDescriptor],
    rng: &mut Rng,
) -> Result<GeneratedSequence, WordGenerationFailure> {
    match config.strategy {
        GenerationStrategy::Structured => {
            match call_target(|| {
                structured_sequence(descriptors, rng, config.sequence_words as usize)
            }) {
                Ok(Ok(generated)) => Ok(generated),
                Ok(Err(error)) => Err(WordGenerationFailure::Exhausted(error)),
                Err(payload) => Err(WordGenerationFailure::DecoderPanic(0, payload)),
            }
        }
        GenerationStrategy::RawWords => rng
            .decoder_accepted_words(config.sequence_words as usize, |raw| {
                call_target(|| seeded::ppu_decode(raw)).map(|decoded| decoded.is_ok())
            })
            .map(|words| GeneratedSequence {
                words,
                features: BTreeSet::new(),
            }),
    }
}

fn run_sequences_inner(
    config: FuzzConfig,
    report: &mut FuzzReport,
    override_words: Option<&[u32]>,
) -> Result<(), FuzzError> {
    config.validate(Some(crate::MAX_SEQUENCE_WORDS))?;
    let iterations = config.case_indices()?;
    let Some(descriptors) = load_descriptors(
        config.strategy,
        iterations.clone().next(),
        report,
        ppu_descriptors,
        CheckIdentity::PpuDecoder,
    )?
    else {
        return Ok(());
    };
    for iteration in iterations {
        report.considered()?;
        let mut rng = Rng::for_case(config.campaign_version, config.seed, iteration);
        let generated = match generate_sequence(config, &descriptors, &mut rng) {
            Ok(generated) => generated,
            Err(WordGenerationFailure::DecoderPanic(raw, payload)) => {
                report.record_target_panic(
                    CheckIdentity::PpuDecoder,
                    None,
                    vec![raw],
                    iteration,
                    payload,
                )?;
                continue;
            }
            Err(WordGenerationFailure::Exhausted(error)) => return Err(error.into()),
        };
        // The generator draws first so substituted words keep the case's state.
        let words = override_words.map_or(generated.words, <[u32]>::to_vec);
        let (mut initial, state_features) =
            state_aware_state_for_sequence(config.strategy, &mut rng)?;
        initial.pc = 0;
        let mut memory = vec![0u8; DATA_LEN];
        rng.fill(&mut memory);
        if words.is_empty() {
            return Err(InvariantError::EmptyGeneratedSequence.into());
        }
        let executing = Cell::new(None);
        let first =
            match call_target(|| run_sequence_tracked(&words, &initial, &memory, &executing)) {
                Ok(Ok(first)) => first,
                Ok(Err(error)) => return Err(error.into()),
                Err(payload) => {
                    report.record_target_panic(
                        CheckIdentity::PpuExecutor,
                        executing.get(),
                        words.clone(),
                        iteration,
                        payload,
                    )?;
                    continue;
                }
            };
        report.reached_many(first.decoded, first.decoded_kinds.iter().copied())?;
        let mut features = generated.features;
        features.extend(state_features);
        let assessment = assess_sequence_case(config.strategy, first.executed, features);
        report.assessed(&assessment)?;
        report.executed(first.executed)?;
        report.observed_effects(
            first
                .observed
                .observation
                .committed_effects
                .iter()
                .map(Effect::kind),
        )?;
        let case = SequenceCase {
            iteration,
            words: &words,
            initial: &initial,
            memory: &memory,
            first: &first,
            assessment: &assessment,
        };
        if assessment.eligibility != CaseEligibility::Eligible {
            case.observe(report, CrossReferenceAsymmetry::None)?;
            continue;
        }
        let Some(asymmetry) = case.check_replay(report)? else {
            case.observe(report, CrossReferenceAsymmetry::TargetPanic)?;
            continue;
        };
        case.observe(report, asymmetry)?;
    }
    Ok(())
}

/// One generated sequence case after its first run.
struct SequenceCase<'a> {
    iteration: u64,
    words: &'a [u32],
    initial: &'a PpuState,
    memory: &'a [u8],
    first: &'a ObservedSequenceRun,
    assessment: &'a CaseAssessment,
}

impl SequenceCase<'_> {
    fn observe(
        &self,
        report: &mut FuzzReport,
        asymmetry: CrossReferenceAsymmetry,
    ) -> Result<(), InvariantError> {
        let first = self.first;
        report.observe_case(
            self.iteration,
            ppu_observation(
                first.executed_kinds.iter().copied(),
                self.assessment,
                PpuTerminalObservation::from_sequence(&first.observed),
                &first.observed.observation.committed_effects,
                first.executed,
                ppu_sequence_changed(self.initial, &first.observed),
                asymmetry,
            ),
        )?;
        Ok(())
    }

    /// The replay's asymmetry, `None` asymmetry for a sequence that asks
    /// for no replay; `Ok(None)` when the replay panicked, recorded here.
    fn check_replay(
        &self,
        report: &mut FuzzReport,
    ) -> Result<Option<CrossReferenceAsymmetry>, FuzzError> {
        if !self.first.observed.deterministic {
            return Ok(Some(CrossReferenceAsymmetry::None));
        }
        let executing = Cell::new(None);
        let second = match call_target(|| {
            run_sequence_tracked(self.words, self.initial, self.memory, &executing)
        }) {
            Ok(Ok(mut second)) => {
                seeded::ppu_replayed(&mut second.observed.observation);
                second
            }
            Ok(Err(error)) => return Err(error.into()),
            Err(payload) => {
                report.record_target_panic(
                    CheckIdentity::PpuExecutor,
                    executing.get(),
                    self.words.to_vec(),
                    self.iteration,
                    payload,
                )?;
                return Ok(None);
            }
        };
        let replay_asymmetry = ppu_sequence_replay_asymmetry(self.first, &second);
        if replay_asymmetry != CrossReferenceAsymmetry::None {
            report.record(
                FindingKind::Nondeterministic,
                SemanticFingerprint {
                    target: FuzzTarget::PpuSequence,
                    instruction_kind: None,
                    check: CheckIdentity::DeterministicReplay,
                    divergence: DivergenceClass::ArchitecturalState,
                    outcome: None,
                    effect: None,
                    component: None,
                },
                self.words.to_vec(),
                self.iteration,
            )?;
        }
        Ok(Some(replay_asymmetry))
    }
}

#[cfg(test)]
#[path = "tests/sequences_tests.rs"]
mod tests;
