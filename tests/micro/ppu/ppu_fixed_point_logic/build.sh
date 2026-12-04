#!/bin/bash
# Build the ppu_fixed_point_logic probe: the fixed-point logical and
# compare instructions at their operand boundaries. ppu/cases.h is
# rendered from cases.tsv by the cellgov_ppu test console_cases and
# committed.
NAME=ppu_fixed_point_logic
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
