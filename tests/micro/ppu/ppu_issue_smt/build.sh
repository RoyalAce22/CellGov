#!/bin/bash
# Build the ppu_issue_smt probe: timed PPU loops beside busy sibling
# threads, each timed with mftb.
NAME=ppu_issue_smt
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
