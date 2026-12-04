#!/bin/bash
# Build the ppu_timebase_reads probe: what mftb and mftbu return back to
# back, across a carry out of the time base's low word, and between two
# threads.
NAME=ppu_timebase_reads
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
