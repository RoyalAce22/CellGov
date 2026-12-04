#!/bin/bash
# Build the ppu_issue_multiply probe: timed PPU multiply chains
# beside a sibling thread that stalls the shared issue point.
NAME=ppu_issue_multiply
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
