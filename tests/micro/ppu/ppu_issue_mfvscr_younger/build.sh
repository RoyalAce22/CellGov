#!/bin/bash
# Build the ppu_issue_mfvscr_younger probe: when the instructions younger
# than an mfvscr issue, timed with mftb.
NAME=ppu_issue_mfvscr_younger
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
