#!/bin/bash
# Build the ppu_lv2_call_lifecycle probe: the create and destroy of each
# LV2 synchronization object class, each timed with mftb.
NAME=ppu_lv2_call_lifecycle
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
