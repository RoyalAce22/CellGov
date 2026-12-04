#!/bin/bash
# Build the ppu_issue_mftb probe: timed loops with and without a
# time-base read, alone and beside a sibling thread that reads it.
NAME=ppu_issue_mftb
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
