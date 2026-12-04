#!/bin/bash
# Build the ppu_issue_fp_store_drain probe: whether a sync, lwsync,
# isync, mffs, mfvscr or sc waits longer after a floating-point store
# than after a fixed-point store, timed with mftb.
NAME=ppu_issue_fp_store_drain
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
