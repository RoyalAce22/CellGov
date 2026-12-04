//! Named-row runner for `execute` tests: a row seeds a fresh PPU state,
//! runs one instruction, and names itself and its inputs when it fails.

use crate::exec::test_support::{exec_no_mem, exec_with_mem};
use crate::exec::ExecuteVerdict;
use crate::instruction::PpuInstruction;
use crate::state::PpuState;
use cellgov_effects::Effect;

/// One instruction and the register inputs that it runs on.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ExecRow<'a> {
    /// The row name, which every failure message prints first.
    pub(crate) name: &'a str,
    pub(crate) insn: PpuInstruction,
    /// The `(register, value)` pairs that the row writes to the GPRs before the run.
    pub(crate) gprs: &'a [(usize, u64)],
    /// The XER[CA] value before the run.
    pub(crate) xer_ca: bool,
}

impl<'a> ExecRow<'a> {
    /// A row with XER[CA] clear.
    pub(crate) const fn new(name: &'a str, insn: PpuInstruction, gprs: &'a [(usize, u64)]) -> Self {
        Self {
            name,
            insn,
            gprs,
            xer_ca: false,
        }
    }

    /// The same row with XER[CA] set to `xer_ca` before the run.
    pub(crate) const fn with_ca(self, xer_ca: bool) -> Self {
        Self { xer_ca, ..self }
    }

    /// A fresh state that holds the row's GPR and XER[CA] inputs.
    pub(crate) fn seeded_state(&self) -> PpuState {
        let mut s = PpuState::new();
        for &(reg, value) in self.gprs {
            s.set_gpr(reg, value);
        }
        s.set_xer_ca(self.xer_ca);
        s
    }

    /// The row name, the instruction and the inputs, for an assert message.
    pub(crate) fn label(&self) -> String {
        format!(
            "{} [{:?}] gprs {:x?} ca {}",
            self.name, self.insn, self.gprs, self.xer_ca
        )
    }

    /// Runs the instruction on `s` with no memory regions.
    ///
    /// # Panics
    ///
    /// Panics with the row label when the verdict is not `Continue`.
    pub(crate) fn run_no_mem(&self, s: &mut PpuState) {
        let verdict = exec_no_mem(&self.insn, s);
        assert_eq!(verdict, ExecuteVerdict::Continue, "{}", self.label());
    }

    /// Runs the instruction on `s` over one plain memory region at address 0.
    ///
    /// The flushed stores go to `effects`, and the caller asserts the verdict.
    pub(crate) fn run_with_mem(
        &self,
        s: &mut PpuState,
        mem: &[u8],
        effects: &mut Vec<Effect>,
    ) -> ExecuteVerdict {
        exec_with_mem(&self.insn, s, 0, mem, effects)
    }
}
