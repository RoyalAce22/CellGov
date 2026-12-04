#!/bin/bash
# Build the ppu_issue_line_cross probe: loads and load and store
# multiples whose bytes cross from one 128-byte line into the next.
NAME=ppu_issue_line_cross
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
