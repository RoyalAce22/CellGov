#!/bin/bash
# Build the ppu_mcrfs_ox probe: what mcrfs copies from FPSCR field 0
# when OX is set. ppu/cases.h is rendered from cases.tsv by the
# cellgov_ppu test console_cases and committed.
NAME=ppu_mcrfs_ox
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
