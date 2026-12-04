#!/bin/bash
# Build the ppu_issue_fp_store_vscr probe: whether each floating-point
# store form waits for an older mfvscr's result, timed with mftb.
NAME=ppu_issue_fp_store_vscr
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
