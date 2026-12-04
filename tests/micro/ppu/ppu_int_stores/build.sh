#!/bin/bash
# Build the ppu_int_stores probe: the integer stores at aligned
# addresses. ppu/cases.h is rendered from cases.tsv by the cellgov_ppu
# test console_cases and committed.
NAME=ppu_int_stores
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
