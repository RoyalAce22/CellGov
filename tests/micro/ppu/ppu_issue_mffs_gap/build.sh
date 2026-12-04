#!/bin/bash
# Build the ppu_issue_mffs_gap probe: how the distance between an mffs
# and an fadd sets the wait, timed with mftb.
NAME=ppu_issue_mffs_gap
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
