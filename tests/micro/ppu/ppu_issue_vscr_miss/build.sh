#!/bin/bash
# Build the ppu_issue_vscr_miss probe: an FP and a VMX load-miss chase,
# each with and without an mtvscr before the load.
NAME=ppu_issue_vscr_miss
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
