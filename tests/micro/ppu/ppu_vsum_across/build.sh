#!/bin/bash
# Build the ppu_vsum_across probe: the vector sum-across instructions
# and the SAT they leave. ppu/cases.h is rendered from
# cases.tsv by the cellgov_ppu test console_cases and committed.
NAME=ppu_vsum_across
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
