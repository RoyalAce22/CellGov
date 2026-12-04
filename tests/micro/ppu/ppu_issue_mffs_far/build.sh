#!/bin/bash
# Build the ppu_issue_mffs_far probe: an fadd or an stfd 20 to 48 li from
# an mffs, timed with mftb.
NAME=ppu_issue_mffs_far
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
