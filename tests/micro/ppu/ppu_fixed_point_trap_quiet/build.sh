#!/bin/bash
# Build the ppu_fixed_point_trap_quiet probe: the trap instructions on
# conditions that do not hold. ppu/cases.h is rendered from cases.tsv by
# the cellgov_ppu test console_cases and committed.
NAME=ppu_fixed_point_trap_quiet
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
