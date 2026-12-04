#!/bin/bash
# Build the ppu_lv2_call_untimed probe: one timed loop per LV2 call no
# other capture times, each timed with mftb.
NAME=ppu_lv2_call_untimed
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
