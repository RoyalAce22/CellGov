#!/bin/bash
# Build the ppu_fixed_point_arith probe: the fixed-point arithmetic
# instructions at their operand boundaries. ppu/cases.h is rendered from
# cases.tsv by the cellgov_ppu test console_cases and committed.
NAME=ppu_fixed_point_arith
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
