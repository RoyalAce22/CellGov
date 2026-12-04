#!/bin/bash
# Build the ppu_issue_mffs_align probe: how the 8-byte slot of an mffs
# and an fadd sets the wait between them, timed with mftb.
NAME=ppu_issue_mffs_align
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
