#!/bin/bash
# Build the ppu_issue_store_queue_full probe: timed PPU loops of stores
# that fill the store queue and a load of the first store's bytes, each
# timed with mftb.
NAME=ppu_issue_store_queue_full
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
