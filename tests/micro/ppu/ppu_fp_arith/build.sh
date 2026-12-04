#!/bin/bash
# Build the ppu_fp_arith probe: the scalar floating-point add,
# subtract, multiply and divide. ppu/cases.h is rendered from cases.tsv
# by the cellgov_ppu test console_cases and committed.
NAME=ppu_fp_arith
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
