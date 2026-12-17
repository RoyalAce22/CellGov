#!/bin/bash
# Build the ppu_issue_sync_sibling probe: timed barriers on one PPE
# thread beside a sibling thread that runs syncs or L2 misses.
NAME=ppu_issue_sync_sibling
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
