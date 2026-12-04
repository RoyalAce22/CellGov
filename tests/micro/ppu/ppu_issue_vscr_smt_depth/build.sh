#!/bin/bash
# Build the ppu_issue_vscr_smt_depth probe: vector chains beside a sibling
# thread whose vector work waits behind its own mtvscr.
NAME=ppu_issue_vscr_smt_depth
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
