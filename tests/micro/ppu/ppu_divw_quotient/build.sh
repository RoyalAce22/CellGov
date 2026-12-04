#!/bin/bash
# Build the ppu_divw_quotient probe: divw over the sign classes, with
# nonzero operand high words. ppu/cases.h is rendered from
# cases.tsv by the cellgov_ppu test console_cases and committed.
NAME=ppu_divw_quotient
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
