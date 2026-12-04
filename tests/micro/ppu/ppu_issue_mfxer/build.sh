#!/bin/bash
# Build the ppu_issue_mfxer probe: what an mfxer costs at issue, timed with mftb.
NAME=ppu_issue_mfxer
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
