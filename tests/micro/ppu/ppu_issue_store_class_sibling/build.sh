#!/bin/bash
# Build the ppu_issue_store_class_sibling probe: timed store-miss runs
# beside a sibling thread whose store misses pile up in one L2
# congruence class, the main thread's or another, or spread over three.
NAME=ppu_issue_store_class_sibling
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
