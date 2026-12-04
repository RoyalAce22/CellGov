#!/bin/bash
# Build the ppu_vunpack probe: the six vector unpack instructions
# over source classes. ppu/cases.h is rendered from
# cases.tsv by the cellgov_ppu test console_cases and committed.
NAME=ppu_vunpack
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
