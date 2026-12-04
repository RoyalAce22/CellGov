#!/bin/bash
# Build the ppu_issue_vscr_lhs probe: what a load that hits a store in
# the store queue costs by load and store form, with and without an
# mtvscr before them, timed with mftb.
NAME=ppu_issue_vscr_lhs
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
