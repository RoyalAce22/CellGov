#!/bin/bash
# Build the ppu_issue_store_gather_hit probe: timed PPU loops of word
# stores to one 16-byte block and a load of bytes in that block, each
# timed with mftb.
NAME=ppu_issue_store_gather_hit
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
