#!/bin/bash
# Build the ppu_spr_moves probe: the special-purpose register moves a
# problem-state program may make. ppu/cases.h is rendered from
# cases.tsv by the cellgov_ppu test console_cases and committed.
NAME=ppu_spr_moves
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
