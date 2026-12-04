#!/bin/bash
# Build the ppu_issue_mfvscr_stores probe: how the count and the addresses
# of the stores at the end of an mfvscr's held work set the next mfvscr's
# wait, timed with mftb.
NAME=ppu_issue_mfvscr_stores
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
