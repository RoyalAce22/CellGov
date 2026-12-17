#!/bin/bash
# Build the ppu_issue_miss_sibling probe: L2 misses on one PPE thread
# beside a sibling thread whose own misses, syncs or both may slow them.
NAME=ppu_issue_miss_sibling
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
