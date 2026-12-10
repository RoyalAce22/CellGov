#!/bin/bash
# Build the ppu_fp_unary_select_sweep probe: the one-operand floating-
# point instructions and fsel.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_fp_unary_select_sweep
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
