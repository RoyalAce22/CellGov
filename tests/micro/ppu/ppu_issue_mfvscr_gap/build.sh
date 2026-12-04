#!/bin/bash
# Build the ppu_issue_mfvscr_gap probe: what part of a younger
# instruction's wait after an mfvscr follows the mfvscr's issue and what
# part its result, timed with mftb.
NAME=ppu_issue_mfvscr_gap
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
