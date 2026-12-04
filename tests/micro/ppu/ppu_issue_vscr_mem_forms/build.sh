#!/bin/bash
# Build the ppu_issue_vscr_mem_forms probe: whether an mtvscr stalls the
# VMX and FP load and store forms ppu_issue_vscr_mem does not time.
NAME=ppu_issue_vscr_mem_forms
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
