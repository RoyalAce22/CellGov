#!/bin/bash
# Build the ppu_mulhwu_high_bit probe: mulhwu with bit 32 of RT set,
# plain and record forms. ppu/cases.h is rendered from
# cases.tsv by the cellgov_ppu test console_cases and committed.
NAME=ppu_mulhwu_high_bit
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
