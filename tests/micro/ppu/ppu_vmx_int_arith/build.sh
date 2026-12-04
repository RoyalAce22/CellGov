#!/bin/bash
# Build the ppu_vmx_int_arith probe: the vector integer add, subtract,
# average, maximum, minimum, multiply and sum instructions.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_vmx_int_arith
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
