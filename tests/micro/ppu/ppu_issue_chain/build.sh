#!/bin/bash
# Build the ppu_issue_chain probe: timed PPU loops of dependent
# fixed-point chains, each timed with mftb.
NAME=ppu_issue_chain
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
