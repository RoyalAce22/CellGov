#!/bin/bash
# Build the ppu_issue_vscr probe: what mfvscr and mtvscr cost at
# issue, timed with mftb.
NAME=ppu_issue_vscr
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
