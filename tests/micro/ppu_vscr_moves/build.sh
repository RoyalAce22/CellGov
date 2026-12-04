#!/bin/bash
# Build the ppu_vscr_moves probe: the VSCR moves.
# ppu/cases.h is rendered from cases.tsv by the cellgov_ppu test
# console_cases and committed.
NAME=ppu_vscr_moves
. "${COMMON:-/src/../common}/build_microtest.sh"
