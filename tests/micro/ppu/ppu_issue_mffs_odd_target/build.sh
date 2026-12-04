#!/bin/bash
# Build the ppu_issue_mffs_odd_target probe: how a taken branch to an
# instruction 4 bytes past an 8-byte boundary times an fadd after an
# mffs, timed with mftb.
NAME=ppu_issue_mffs_odd_target
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
