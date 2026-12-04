#!/bin/bash
# Build the ppu_issue_mffs_stfd probe: how far an stfd sits from an
# mffs sets the wait of the next mffs, timed with mftb.
NAME=ppu_issue_mffs_stfd
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
