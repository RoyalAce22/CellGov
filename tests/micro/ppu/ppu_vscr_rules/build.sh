#!/bin/bash
# Build the ppu_vscr_rules probe: the VSCR's own rules over several words.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_vscr_rules
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
