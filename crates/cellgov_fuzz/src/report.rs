//! Pure result records returned by the fuzz engines.

use std::collections::{BTreeMap, BTreeSet};

use cellgov_effects::EffectKind;
use cellgov_ppu::instruction::fuzz::PpuFuzzKind;
use cellgov_ppu::observation::PpuObservationComponent;
use cellgov_spu::instruction::SpuInstructionKind;
use cellgov_spu::observation::SpuObservationComponent;

use crate::case::{CaseAssessment, CaseEligibility, CaseFeature, EligibilityReason};
use crate::error::{FuzzError, InvariantError};
use crate::retention::{
    CampaignDistribution, RetainedCases, RetentionClass, RetentionConfig, RetentionDecision,
    SemanticObservation, TrialMetrics,
};
use crate::TargetPanicPayload;

/// Stable interpreter-owned identity of a decoded instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum InstructionIdentity {
    /// Exact PPU instruction identity, including family sub-operations.
    Ppu(PpuFuzzKind),
    /// Exact SPU instruction identity.
    Spu(SpuInstructionKind),
}

/// Fuzz engine whose case produced a finding.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub enum FuzzTarget {
    /// One decoded PPU instruction.
    PpuInstruction,
    /// A short PPU instruction sequence.
    PpuSequence,
    /// One decoded SPU instruction.
    SpuInstruction,
    /// A short SPU instruction sequence.
    SpuSequence,
}

use crate::{GenerationStrategy, ReplayCoordinates};

/// Validation rule or target boundary associated with a finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CheckIdentity {
    /// PPU decoder call.
    PpuDecoder,
    /// SPU decoder call.
    SpuDecoder,
    /// PPU executor call.
    PpuExecutor,
    /// SPU executor call.
    SpuExecutor,
    /// Deterministic replay comparison.
    DeterministicReplay,
    /// PPU record-form CR0 relation.
    PpuRecordCr0,
    /// PPU record-form CR1 relation.
    PpuRecordCr1,
    /// PPU vector record-form CR6 relation.
    PpuRecordCr6,
    /// PPU overflow-enable XER relation.
    PpuOverflowEnable,
    /// Checks that ignored word bits and false targets leave the complete observation unchanged.
    SpuIgnoredField,
    /// Checks that count bits a shift or rotate masks off leave the result unchanged.
    SpuCountMasking,
    /// Checks that rewriting shufb control bytes within their class leaves the result unchanged.
    SpuShufbControlClass,
    /// Checks that an immediate form equals its register form with the immediate splatted.
    SpuImmediateRegister,
    /// Checks that swapping RA and RB of a symmetric operation leaves the observation unchanged.
    SpuCommutative,
    /// Checks that an element-wise operation commutes with a swap of doublewords.
    SpuSlotPermutation,
    /// Checks that a conditional branch goes where the opposite branch goes on the zero-compare mask.
    SpuCompareBranch,
    /// Checks that an SPU sequence and its partner leave the same observed state.
    SpuSequenceRelation(cellgov_spu::fuzz::SpuSequenceRelationId),
    /// Interpreter-owned legal-outcome contract.
    LegalOutcome,
    /// Interpreter-owned legal-effect contract.
    LegalEffect,
    /// Interpreter-owned SPU state and effect footprint.
    AllowedFootprint,
    /// Sequence program-counter contract.
    ProgramCounter,
    /// Caller-supplied external reference.
    ExternalReference,
}

impl CheckIdentity {
    /// The check's stable name: a sequence relation's row name, or the
    /// variant name of any other check.
    pub fn name(&self) -> String {
        match self {
            Self::SpuSequenceRelation(relation) => format!("{relation:?}"),
            other => format!("{other:?}"),
        }
    }
}

/// Semantic class of a disagreement or target failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DivergenceClass {
    /// Target code panicked.
    TargetPanic,
    /// Replayed architectural state differed.
    ArchitecturalState,
    /// Two explicitly named references disagreed.
    ReferenceDisagreement,
    /// Execution returned an outcome outside its contract.
    Outcome,
    /// Execution emitted an effect outside its contract.
    Effect,
    /// Execution produced an invalid control-flow state.
    ControlFlow,
    /// The case is outside implemented behavior.
    Unsupported,
    /// The architecture leaves the case undefined.
    Undefined,
}

/// Typed terminal outcome used when it contributes to semantic identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum OutcomeIdentity {
    /// Ordinary PPU completion.
    PpuContinue,
    /// PPU branch.
    PpuBranch,
    /// PPU system-call boundary.
    PpuSyscall,
    /// PPU architectural fault.
    PpuFault,
    /// PPU memory fault.
    PpuMemoryFault,
    /// PPU store-buffer refusal.
    PpuBufferFull,
    /// PPU sequence stopped when its next word did not decode.
    PpuDecodeRefusal,
    /// PPU execution emitted a batch the commit contract refused.
    PpuCommitRefusal,
    /// Ordinary SPU completion.
    SpuContinue,
    /// SPU branch.
    SpuBranch,
    /// SPU runtime yield.
    SpuYield,
    /// SPU committed-memory read.
    SpuMemoryRead,
    /// SPU architectural fault.
    SpuFault,
    /// SPU sequence stopped when its next word did not decode.
    SpuDecodeRefusal,
    /// SPU stopped by its own instruction.
    SpuStop,
}

/// The observation component a state-comparing check found different.
///
/// Several components share one divergence class. A footprint or
/// relation finding names the component as well, so two stray writes to
/// different components are two finding identities. One identity in two
/// bounded finding slots would hide a third finding class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ComponentIdentity {
    /// A component of a PPU observation.
    Ppu(PpuObservationComponent),
    /// A component of an SPU observation.
    Spu(SpuObservationComponent),
}

/// Stable identity used to bucket and rank semantically equal findings.
///
/// Fingerprints let callers group redundant failures before they rank diverse
/// cases. Equal fingerprints sort late, distinct ones early, the order a
/// furthest-point-first ranking produces. [Chen2013 p:3 s:2.2 Ranking Test Cases]
/// The check and divergence fields record behavioral asymmetry across
/// references, the per-reference output tuple that output delta-diversity
/// tracks. [Petsios2017 p:619 s:III.A Guidance Engines]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemanticFingerprint {
    /// Engine that produced the finding.
    pub target: FuzzTarget,
    /// Stable decoded instruction kind, when decode succeeded.
    pub instruction_kind: Option<InstructionIdentity>,
    /// Reference or validation rule that detected the failure.
    pub check: CheckIdentity,
    /// Kind of semantic disagreement.
    pub divergence: DivergenceClass,
    /// Relevant execution outcome, when one exists.
    pub outcome: Option<OutcomeIdentity>,
    /// Relevant effect class, when one exists.
    pub effect: Option<EffectKind>,
    /// Observation component the check found different, when it names one.
    pub component: Option<ComponentIdentity>,
}

/// A validation rule that failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FindingKind {
    /// Target code panicked inside a decoder or executor boundary.
    TargetPanic,
    /// Identical inputs produced a different result.
    Nondeterministic,
    /// A metamorphic relation violated its declared contract.
    MetamorphicViolation,
    /// Execution returned a result class outside the descriptor.
    IllegalOutcome,
    /// Execution emitted an effect class outside the descriptor.
    IllegalEffect,
    /// Execution changed SPU state outside the instruction's allowed footprint.
    IllegalFootprint,
    /// An instruction sequence produced an invalid program counter.
    InvalidProgramCounter,
    /// The target explicitly classified the case as unsupported.
    Unsupported,
    /// The target explicitly classified the case as architecturally undefined.
    Undefined,
}

impl FindingKind {
    /// Whether a finding of this kind fails the run.
    ///
    /// [`FindingKind::Unsupported`] and [`FindingKind::Undefined`]
    /// classify a case the target did not check, so they count as none.
    pub const fn fails_the_run(self) -> bool {
        !matches!(self, Self::Unsupported | Self::Undefined)
    }
}

/// How many findings in `counts` fail the run; see
/// [`FindingKind::fails_the_run`].
pub fn failing_findings(counts: &BTreeMap<FindingKind, u64>) -> u64 {
    counts
        .iter()
        .filter(|(kind, _)| kind.fails_the_run())
        .fold(0u64, |total, (_, count)| total.saturating_add(*count))
}

/// One reproducible validation failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// Stable semantic identity used for bucketing and triage.
    pub fingerprint: SemanticFingerprint,
    /// Broad finding category.
    pub kind: FindingKind,
    /// Exact coordinates for deterministic replay.
    pub replay: ReplayCoordinates,
    /// Original unreduced instruction words.
    pub original_words: Vec<u32>,
    /// Case observation, when execution reached semantic classification.
    pub observation: Option<SemanticObservation>,
    /// Reduction state; failures retain the original and replay coordinates above.
    pub reduction: ReductionOutcome,
    /// Deterministic panic payload classification for target panics.
    pub panic_payload: Option<TargetPanicPayload>,
}

/// Result of attempting to reduce a finding reproducer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReductionOutcome {
    /// No reduction attempt exists.
    NotAttempted,
    /// Reduction produced smaller case words with the same fingerprint.
    Reduced(Vec<u32>),
    /// Every candidate lost the finding; the original case is already minimal.
    Irreducible,
    /// Reduction failed; the finding still carries the original reproducer.
    Failed(crate::ReductionError),
}

/// Pure summary returned by a fuzz engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FuzzReport {
    /// Engine that ran.
    pub target: FuzzTarget,
    /// Master seed.
    pub seed: u64,
    /// Records how the run constructed input.
    pub strategy: GenerationStrategy,
    /// Cases considered, including decode refusals.
    pub cases: u64,
    /// Decoded cases, or decoded instruction words for a sequence engine.
    pub decoded: u64,
    /// Cases eligible for their selected semantic check.
    pub eligible_cases: u64,
    /// Counts cases that CellGov refuses for an unmodeled precondition.
    pub unsupported_cases: u64,
    /// Counts cases for which the architecture does not define the selected check.
    pub undefined_cases: u64,
    /// Counts eligibility reasons in assessed cases.
    pub eligibility_reasons: BTreeMap<EligibilityReason, u64>,
    /// Counts semantic features in assessed cases.
    pub case_features: BTreeMap<CaseFeature, u64>,
    /// Counts guest-visible effect classes that executed cases emit.
    pub effect_classes: BTreeMap<EffectKind, u64>,
    /// Counts executed partners for each metamorphic relation.
    pub metamorphic_executions: BTreeMap<CheckIdentity, u64>,
    /// Counts inapplicable partners for each metamorphic relation.
    pub metamorphic_inapplicable: BTreeMap<CheckIdentity, u64>,
    /// Counts instructions that assessed cases execute.
    pub executed_steps: u64,
    /// Records the largest instruction depth that one case executes.
    pub max_executed_depth: u64,
    /// Ordered retained cases from this run.
    pub retained_cases: RetainedCases,
    /// Separate attempt, eligibility, execution-depth, and retention distributions.
    pub distribution: CampaignDistribution,
    /// Stable instruction kinds reached.
    pub instruction_kinds: BTreeSet<InstructionIdentity>,
    /// The SPU channels, MFC commands and event sources the run reached.
    pub spu_facilities: SpuFacilityCoverage,
    /// Finding counts by rule.
    pub finding_counts: BTreeMap<FindingKind, u64>,
    /// First bounded set of reproducible findings.
    pub findings: Vec<Finding>,
    /// What each retained sequence-relation finding diverged in, bounded
    /// like the findings.
    pub sequence_relation_divergences: Vec<SequenceRelationDivergence>,
    /// The reduced start state of each retained sequence-relation finding,
    /// bounded like the findings.
    pub relation_counterexamples: Vec<crate::spu::RelationCounterexample>,
    /// Each stored counterexample the run replayed before its first case.
    pub stored_replays: Vec<StoredReplay>,
    max_findings: usize,
    pub(crate) sequence_words: u32,
}

/// The SPU facilities a run reached.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpuFacilityCoverage {
    /// Each channel an `rdch`, `wrch` or `rchcnt` named.
    pub channels: BTreeSet<u8>,
    /// Each MFC command opcode a write of `MFC_Cmd` issued.
    pub mfc_opcodes: BTreeSet<u16>,
    /// Each event bit that was pending at some point, as its mask.
    pub event_sources: BTreeSet<u32>,
}

impl SpuFacilityCoverage {
    /// Adds everything `other` reached.
    pub(crate) fn merge(&mut self, other: &Self) {
        self.channels.extend(&other.channels);
        self.mfc_opcodes.extend(&other.mfc_opcodes);
        self.event_sources.extend(&other.event_sources);
    }
}

/// How an SPU sequence and its partner differed from one start state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SequenceRelationDivergence {
    /// The relation row.
    pub relation: cellgov_spu::fuzz::SpuSequenceRelationId,
    /// The case that found it.
    pub case_index: u64,
    /// The first component, in comparison order, that differs.
    pub first_component: cellgov_spu::observation::SpuObservationComponent,
    /// The registers both sides started from.
    pub start_registers: Box<[[u8; 16]; cellgov_spu::state::SPU_REG_COUNT]>,
    /// The real register of each symbolic register.
    pub assignment: Vec<u8>,
    /// Each differing register, with its number of differing bits.
    pub bit_distance: Vec<(u8, u32)>,
    /// Each differing word, as `(register, word)`.
    pub differing_words: Vec<(u8, u8)>,
}

/// One stored counterexample replayed before a campaign's first case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredReplay {
    /// The fixture's name.
    pub name: String,
    /// The fixture's row.
    pub relation: cellgov_spu::fuzz::SpuSequenceRelationId,
    /// How the row still diverges from the stored start state; `None` when
    /// the two sides now match there.
    pub divergence: Option<SequenceRelationDivergence>,
}

impl FuzzReport {
    pub(crate) fn new(
        target: FuzzTarget,
        seed: u64,
        strategy: GenerationStrategy,
        retention: RetentionConfig,
        max_findings: usize,
        sequence_words: u32,
    ) -> Self {
        Self {
            target,
            seed,
            strategy,
            cases: 0,
            decoded: 0,
            eligible_cases: 0,
            unsupported_cases: 0,
            undefined_cases: 0,
            eligibility_reasons: BTreeMap::new(),
            case_features: BTreeMap::new(),
            effect_classes: BTreeMap::new(),
            metamorphic_executions: BTreeMap::new(),
            metamorphic_inapplicable: BTreeMap::new(),
            executed_steps: 0,
            max_executed_depth: 0,
            retained_cases: RetainedCases::from_config_unchecked(retention),
            distribution: CampaignDistribution::default(),
            instruction_kinds: BTreeSet::new(),
            spu_facilities: SpuFacilityCoverage::default(),
            finding_counts: BTreeMap::new(),
            findings: Vec::new(),
            sequence_relation_divergences: Vec::new(),
            relation_counterexamples: Vec::new(),
            stored_replays: Vec::new(),
            max_findings,
            sequence_words,
        }
    }

    /// Keeps `divergence` while fewer than the retained-finding bound are held.
    pub(crate) fn sequence_relation_diverged(&mut self, divergence: SequenceRelationDivergence) {
        if self.sequence_relation_divergences.len() < self.max_findings {
            self.sequence_relation_divergences.push(divergence);
        }
    }

    /// Whether the next relation counterexample is still retained.
    pub(crate) fn retains_relation_counterexample(&self) -> bool {
        self.relation_counterexamples.len() < self.max_findings
    }

    /// Keeps `counterexample` while fewer than the retained-finding bound
    /// are held.
    pub(crate) fn relation_counterexample(
        &mut self,
        counterexample: crate::spu::RelationCounterexample,
    ) {
        if self.relation_counterexamples.len() < self.max_findings {
            self.relation_counterexamples.push(counterexample);
        }
    }

    /// Records a stored replay. One that still diverges counts as a
    /// metamorphic violation; the fixture is its reproducer, so the report
    /// retains no finding for it.
    pub(crate) fn stored_replayed(&mut self, replay: StoredReplay) -> Result<(), InvariantError> {
        if replay.divergence.is_some() {
            let count = self
                .finding_counts
                .entry(FindingKind::MetamorphicViolation)
                .or_insert(0);
            *count = count
                .checked_add(1)
                .ok_or(InvariantError::CounterOverflow {
                    counter: "finding count",
                })?;
        }
        self.stored_replays.push(replay);
        Ok(())
    }

    pub(crate) fn considered(&mut self) -> Result<(), InvariantError> {
        self.cases = self
            .cases
            .checked_add(1)
            .ok_or(InvariantError::CounterOverflow { counter: "cases" })?;
        self.distribution.attempted =
            self.distribution
                .attempted
                .checked_add(1)
                .ok_or(InvariantError::CounterOverflow {
                    counter: "attempted distribution",
                })?;
        Ok(())
    }

    pub(crate) fn reached(&mut self, kind: InstructionIdentity) -> Result<(), InvariantError> {
        self.decoded = self
            .decoded
            .checked_add(1)
            .ok_or(InvariantError::CounterOverflow { counter: "decoded" })?;
        self.instruction_kinds.insert(kind);
        Ok(())
    }

    pub(crate) fn reached_many(
        &mut self,
        count: u64,
        kinds: impl IntoIterator<Item = InstructionIdentity>,
    ) -> Result<(), InvariantError> {
        self.decoded = self
            .decoded
            .checked_add(count)
            .ok_or(InvariantError::CounterOverflow { counter: "decoded" })?;
        self.instruction_kinds.extend(kinds);
        Ok(())
    }

    pub(crate) fn reached_facilities(&mut self, coverage: &SpuFacilityCoverage) {
        self.spu_facilities.merge(coverage);
    }

    pub(crate) fn assessed(&mut self, assessment: &CaseAssessment) -> Result<(), InvariantError> {
        let counter = match assessment.eligibility {
            CaseEligibility::Eligible => &mut self.eligible_cases,
            CaseEligibility::Unsupported => &mut self.unsupported_cases,
            CaseEligibility::Undefined => &mut self.undefined_cases,
        };
        *counter = counter
            .checked_add(1)
            .ok_or(InvariantError::CounterOverflow {
                counter: "case eligibility",
            })?;
        let eligibility_count = self
            .distribution
            .eligibility
            .entry(assessment.eligibility)
            .or_insert(0);
        *eligibility_count =
            eligibility_count
                .checked_add(1)
                .ok_or(InvariantError::CounterOverflow {
                    counter: "eligibility distribution",
                })?;
        for reason in &assessment.reasons {
            let count = self.eligibility_reasons.entry(*reason).or_insert(0);
            *count = count
                .checked_add(1)
                .ok_or(InvariantError::CounterOverflow {
                    counter: "eligibility reason",
                })?;
        }
        for feature in &assessment.features {
            let count = self.case_features.entry(*feature).or_insert(0);
            *count = count
                .checked_add(1)
                .ok_or(InvariantError::CounterOverflow {
                    counter: "case feature",
                })?;
        }
        Ok(())
    }

    pub(crate) fn executed(&mut self, depth: u64) -> Result<(), InvariantError> {
        self.executed_steps =
            self.executed_steps
                .checked_add(depth)
                .ok_or(InvariantError::CounterOverflow {
                    counter: "executed steps",
                })?;
        self.max_executed_depth = self.max_executed_depth.max(depth);
        let depth_count = self.distribution.executed_depths.entry(depth).or_insert(0);
        *depth_count = depth_count
            .checked_add(1)
            .ok_or(InvariantError::CounterOverflow {
                counter: "executed-depth distribution",
            })?;
        Ok(())
    }

    pub(crate) fn observe_case(
        &mut self,
        case_index: u64,
        observation: SemanticObservation,
    ) -> Result<RetentionDecision, InvariantError> {
        for finding in &mut self.findings {
            if finding.replay.case_index == case_index {
                finding.observation = Some(observation.clone());
            }
        }
        let decision = self.retained_cases.consider(case_index, observation);
        let count = self
            .distribution
            .retention
            .entry(RetentionClass::from(decision))
            .or_insert(0);
        *count = count
            .checked_add(1)
            .ok_or(InvariantError::CounterOverflow {
                counter: "retention distribution",
            })?;
        Ok(decision)
    }

    pub(crate) fn observed_effects(
        &mut self,
        effects: impl IntoIterator<Item = EffectKind>,
    ) -> Result<(), InvariantError> {
        for effect in effects {
            let count = self.effect_classes.entry(effect).or_insert(0);
            *count = count
                .checked_add(1)
                .ok_or(InvariantError::CounterOverflow {
                    counter: "effect class",
                })?;
        }
        Ok(())
    }

    pub(crate) fn metamorphic_executed(
        &mut self,
        relation: CheckIdentity,
    ) -> Result<(), InvariantError> {
        let count = self.metamorphic_executions.entry(relation).or_insert(0);
        *count = count
            .checked_add(1)
            .ok_or(InvariantError::CounterOverflow {
                counter: "metamorphic executions",
            })?;
        Ok(())
    }

    pub(crate) fn metamorphic_skipped(
        &mut self,
        relation: CheckIdentity,
    ) -> Result<(), InvariantError> {
        let count = self.metamorphic_inapplicable.entry(relation).or_insert(0);
        *count = count
            .checked_add(1)
            .ok_or(InvariantError::CounterOverflow {
                counter: "inapplicable metamorphic relations",
            })?;
        Ok(())
    }

    /// Reports the exact eligible-case ratio without floating-point rounding.
    pub fn eligibility_rate(&self) -> Option<(u64, u64)> {
        let classified = self
            .eligible_cases
            .checked_add(self.unsupported_cases)?
            .checked_add(self.undefined_cases)?;
        (classified != 0).then_some((self.eligible_cases, classified))
    }

    /// Returns the equal-budget evaluation metrics for this run.
    pub fn trial_metrics(&self) -> TrialMetrics {
        TrialMetrics {
            seed: self.seed,
            attempted: self.distribution.attempted,
            eligible: self.eligible_cases,
            executed: self.executed_steps,
            retained: self.retained_cases.entries().len() as u64,
        }
    }

    pub(crate) fn finding(&mut self, finding: Finding) -> Result<(), InvariantError> {
        let count = self.finding_counts.entry(finding.kind).or_insert(0);
        *count = count
            .checked_add(1)
            .ok_or(InvariantError::CounterOverflow {
                counter: "finding count",
            })?;
        if self.findings.len() < self.max_findings {
            self.findings.push(finding);
        }
        Ok(())
    }

    /// Records one unreduced finding for case `iteration` of this campaign.
    pub(crate) fn record(
        &mut self,
        kind: FindingKind,
        fingerprint: SemanticFingerprint,
        original_words: Vec<u32>,
        iteration: u64,
    ) -> Result<(), InvariantError> {
        let replay = self.replay(iteration);
        self.finding(Finding {
            fingerprint,
            kind,
            replay,
            original_words,
            observation: None,
            reduction: ReductionOutcome::NotAttempted,
            panic_payload: None,
        })
    }

    /// Records a target panic at `check` for case `iteration`.
    ///
    /// The panic payload is evidence only. It is not part of the fingerprint.
    pub(crate) fn record_target_panic(
        &mut self,
        check: CheckIdentity,
        instruction_kind: Option<InstructionIdentity>,
        original_words: Vec<u32>,
        iteration: u64,
        payload: TargetPanicPayload,
    ) -> Result<(), InvariantError> {
        let replay = self.replay(iteration);
        self.finding(Finding {
            fingerprint: SemanticFingerprint {
                target: self.target,
                instruction_kind,
                check,
                divergence: DivergenceClass::TargetPanic,
                outcome: None,
                effect: None,
                component: None,
            },
            kind: FindingKind::TargetPanic,
            replay,
            original_words,
            observation: None,
            reduction: ReductionOutcome::NotAttempted,
            panic_payload: Some(payload),
        })
    }

    fn replay(&self, iteration: u64) -> ReplayCoordinates {
        ReplayCoordinates::new(
            self.target,
            self.strategy,
            self.seed,
            iteration,
            self.sequence_words,
        )
    }

    /// Whether the engine found no validation failure.
    pub fn is_clean(&self) -> bool {
        self.finding_counts.is_empty()
    }
}

/// Terminal classification of a fuzz-engine invocation.
///
/// Target disagreement and target crashes remain distinct findings, the way a
/// test analyzer files crashes, abnormal ends and output differences apart.
/// [McKeeman1998 p:105 s:Test Analysis]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunOutcome {
    /// Every scheduled case completed without a finding.
    CleanCompletion,
    /// At least one semantic check found a disagreement.
    SemanticFinding,
    /// Target code panicked inside a decoder or executor boundary.
    TargetPanic,
    /// The caller stopped scheduling at a deterministic boundary.
    Cancelled,
    /// No finding, no eligible case, and no unsupported or undefined case:
    /// nothing reached a check.
    NoEligibleCases,
    /// No finding, no clean eligible completion, and the run met unsupported
    /// cases only.
    UnsupportedCase,
    /// No finding, no clean eligible completion, and the run met
    /// architecturally undefined cases only.
    UndefinedCase,
    /// No finding, no clean eligible completion, and the run met both
    /// unsupported and undefined cases.
    UnsupportedAndUndefinedCases,
    /// The harness itself failed; this is not a target finding.
    HarnessFailure(FuzzError),
}

/// A structured fuzz-engine result, including partial evidence on failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FuzzRun {
    /// Terminal run classification.
    pub outcome: RunOutcome,
    /// Cases and findings completed before the terminal outcome.
    pub report: FuzzReport,
}

impl FuzzRun {
    pub(crate) fn completed(report: FuzzReport) -> Self {
        let has_unsupported = report.unsupported_cases != 0
            || report
                .finding_counts
                .contains_key(&FindingKind::Unsupported);
        let has_undefined = report.undefined_cases != 0
            || report.finding_counts.contains_key(&FindingKind::Undefined);
        let outcome = if report
            .finding_counts
            .contains_key(&FindingKind::TargetPanic)
        {
            RunOutcome::TargetPanic
        } else if report
            .finding_counts
            .keys()
            .any(|kind| kind.fails_the_run())
        {
            RunOutcome::SemanticFinding
        } else if report.is_clean() && report.eligible_cases != 0 {
            RunOutcome::CleanCompletion
        } else {
            // A clean report with no eligible case proves nothing about the
            // target; it never reads as a clean completion.
            match (has_unsupported, has_undefined) {
                (true, false) => RunOutcome::UnsupportedCase,
                (false, true) => RunOutcome::UndefinedCase,
                (true, true) => RunOutcome::UnsupportedAndUndefinedCases,
                (false, false) => RunOutcome::NoEligibleCases,
            }
        };
        Self { outcome, report }
    }

    pub(crate) fn failed(report: FuzzReport, error: impl Into<FuzzError>) -> Self {
        Self {
            outcome: RunOutcome::HarnessFailure(error.into()),
            report,
        }
    }

    pub(crate) fn cancelled(report: FuzzReport) -> Self {
        Self {
            outcome: RunOutcome::Cancelled,
            report,
        }
    }
}

#[cfg(test)]
#[path = "tests/report_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/report_record_tests.rs"]
mod record_tests;
