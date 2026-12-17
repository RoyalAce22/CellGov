#!/bin/bash
# Build the ppu_issue_store_class_flush_gap probe: timed store misses to
# a pair of lines in one L2 congruence class, right after their lines'
# dcbf or long after it, with the lines dirty or clean at the dcbf.
NAME=ppu_issue_store_class_flush_gap
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
