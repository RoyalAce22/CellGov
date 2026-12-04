#!/bin/bash
# Build the ppu_vshift_whole probe: the whole-register vector shifts
# and the SAT they leave. ppu/cases.h is rendered from
# cases.tsv by the cellgov_ppu test console_cases and committed.
NAME=ppu_vshift_whole
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
