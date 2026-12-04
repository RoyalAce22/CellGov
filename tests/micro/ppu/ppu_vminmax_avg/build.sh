#!/bin/bash
# Build the ppu_vminmax_avg probe: the vector maximum, minimum and
# average instructions over operand classes. ppu/cases.h is rendered from
# cases.tsv by the cellgov_ppu test console_cases and committed.
NAME=ppu_vminmax_avg
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
