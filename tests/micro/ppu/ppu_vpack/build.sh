#!/bin/bash
# Build the ppu_vpack probe: the vector pack instructions
# and the SAT they leave. ppu/cases.h is rendered from
# cases.tsv by the cellgov_ppu test console_cases and committed.
NAME=ppu_vpack
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
