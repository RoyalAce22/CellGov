#!/bin/bash
# Build the ppu_issue_derat_cross probe: what a load across a 4 KB block
# boundary costs when the data ERAT holds neither, the first, the second
# or both of its blocks, timed with mftb.
NAME=ppu_issue_derat_cross
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
