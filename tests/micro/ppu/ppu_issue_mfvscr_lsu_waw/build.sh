#!/bin/bash
# Build the ppu_issue_mfvscr_lsu_waw probe: the loads and stores younger
# than an mfvscr, and runs of fixed-point writes, timed with mftb.
NAME=ppu_issue_mfvscr_lsu_waw
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
