#!/bin/bash
# Build the ppu_issue_vscr_smt probe: mtvscr and vector chains beside a
# sibling thread whose own rate the probe counts without a time base.
NAME=ppu_issue_vscr_smt
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
