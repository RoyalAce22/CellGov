#!/bin/bash
# Build the ppu_issue_vscr_mem probe: whether an mtvscr stalls the VMX
# and FP loads and stores after it, timed with mftb.
NAME=ppu_issue_vscr_mem
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
