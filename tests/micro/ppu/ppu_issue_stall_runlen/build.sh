#!/bin/bash
# Build the ppu_issue_stall_runlen probe: loops of 8 or 16 addi, a hit and
# a store, each timed over 2048, 16384 and 65536 iterations, alone and
# beside a stalling sibling thread.
NAME=ppu_issue_stall_runlen
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
