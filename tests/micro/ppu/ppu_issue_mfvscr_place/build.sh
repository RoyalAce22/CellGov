#!/bin/bash
# Build the ppu_issue_mfvscr_place probe: where in a 128-byte line an
# mfvscr, li and store loop starts, and how many stores end it, timed
# with mftb.
NAME=ppu_issue_mfvscr_place
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
