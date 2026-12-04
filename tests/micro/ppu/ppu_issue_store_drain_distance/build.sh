#!/bin/bash
# Build the ppu_issue_store_drain_distance probe: how long a drain after a
# store waits for it, timed with mftb.
NAME=ppu_issue_store_drain_distance
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
