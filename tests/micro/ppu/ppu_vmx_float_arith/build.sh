#!/bin/bash
# Build the ppu_vmx_float_arith probe: the vector floating-point
# arithmetic, compare, convert, round and estimate instructions.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_vmx_float_arith
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
