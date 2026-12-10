#!/bin/bash
# Build the ppu_fp_double_arith_sweep probe: fadd, fsub, fmul and fdiv
# over every ordered pair of the double set.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_fp_double_arith_sweep
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
