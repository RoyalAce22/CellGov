#!/bin/bash
# Build the ppu_issue_vscr_smt_lsu probe: load and store chains beside a
# sibling thread of mtvscr whose own rate the probe counts without a time
# base.
NAME=ppu_issue_vscr_smt_lsu
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
