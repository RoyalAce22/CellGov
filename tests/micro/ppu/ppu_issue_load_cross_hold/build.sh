#!/bin/bash
# Build the ppu_issue_load_cross_hold probe: whether an integer load across
# a 32-byte sector holds the instructions after it for its data when the
# line is already in flight from a touch, or when a store to some of its
# bytes forwards to it, timed with mftb.
NAME=ppu_issue_load_cross_hold
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
