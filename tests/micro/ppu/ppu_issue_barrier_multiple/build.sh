#!/bin/bash
# Build the ppu_issue_barrier_multiple probe: what a barrier costs after
# a store multiple or a store string, by word count and by the work
# between the store and the barrier, timed with mftb.
NAME=ppu_issue_barrier_multiple
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
