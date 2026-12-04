#!/bin/bash
# Build the ppu_issue_stmw_barrier_words probe: what an lwsync and a
# sync cost after a store multiple of 1 to 8 words, timed with mftb.
NAME=ppu_issue_stmw_barrier_words
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
