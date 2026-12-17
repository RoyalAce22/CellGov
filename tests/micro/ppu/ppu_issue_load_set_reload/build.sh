#!/bin/bash
# Build the ppu_issue_load_set_reload probe: whether a load of an L2 line
# waits less when the last reload into its L1 set came from a demand load
# of a memory line, timed with mftb.
NAME=ppu_issue_load_set_reload
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
