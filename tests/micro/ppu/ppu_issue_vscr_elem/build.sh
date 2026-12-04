#!/bin/bash
# Build the ppu_issue_vscr_elem probe: which VMX element stores and
# single-precision FP loads an mtvscr holds past its fence, timed with mftb.
NAME=ppu_issue_vscr_elem
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
