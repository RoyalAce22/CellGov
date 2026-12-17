#!/bin/bash
# Build the ppu_issue_store_class_fill_gap probe: dcbf of dirty lines
# and timed store misses to them, a varied distance after the lines'
# last fill.
NAME=ppu_issue_store_class_fill_gap
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
