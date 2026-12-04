#!/bin/bash
# Build the ppu_lv2_call_sizes probe: the PRX module calls on five
# modules and the memory allocate and free calls at six sizes, each call
# timed alone with mftb.
NAME=ppu_lv2_call_sizes
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
