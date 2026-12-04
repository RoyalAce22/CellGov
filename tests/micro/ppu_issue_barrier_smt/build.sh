#!/bin/bash
# Build the ppu_issue_barrier_smt probe: what a sync, lwsync or isync
# loop costs beside a sibling PPU thread, and what share of its rate the
# sibling keeps beside it, timed with mftb.
NAME=ppu_issue_barrier_smt
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../common}/build_microtest.sh"
