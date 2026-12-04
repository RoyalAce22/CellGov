#!/bin/bash
# Build the ppu_issue_multiple probe: timed PPU loops of stmw and lmw,
# each timed with mftb.
NAME=ppu_issue_multiple
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
