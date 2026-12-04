#!/bin/bash
# Build the ppu_lv2_call_refusals probe: one timed loop per LV2 call that
# refuses an object ID the kernel never issued, each timed with mftb.
NAME=ppu_lv2_call_refusals
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
