#!/bin/bash
# Build the ppu_sched_third probe: how LV2 shares the PPE's two hardware
# threads among three runnable PPU threads, read from the time base.
NAME=ppu_sched_third
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
