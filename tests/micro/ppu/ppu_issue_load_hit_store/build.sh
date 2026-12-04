#!/bin/bash
# Build the ppu_issue_load_hit_store probe: timed PPU loops of a load
# that hits a store still in the store queue, each timed with mftb.
NAME=ppu_issue_load_hit_store
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
