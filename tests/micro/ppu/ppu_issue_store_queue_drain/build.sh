#!/bin/bash
# Build the ppu_issue_store_queue_drain probe: timed PPU loops of
# doubleword stores past the store queue's capacity, with different
# counts, addresses and spacing, each timed with mftb.
NAME=ppu_issue_store_queue_drain
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
