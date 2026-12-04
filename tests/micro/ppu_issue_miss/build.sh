#!/bin/bash
# Build the ppu_issue_miss probe: a load-miss chase beside a
# stalling sibling thread.
NAME=ppu_issue_miss
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../common}/build_microtest.sh"
