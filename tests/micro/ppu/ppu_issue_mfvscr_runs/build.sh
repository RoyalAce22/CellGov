#!/bin/bash
# Build the ppu_issue_mfvscr_runs probe: how a run of independent
# vector-scalar ops after an mfvscr issues, and when the next mfvscr
# issues after it, timed with mftb.
NAME=ppu_issue_mfvscr_runs
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
