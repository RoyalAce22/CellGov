#!/bin/bash
# Build the ppu_issue_priority probe: timed chains beside a sibling
# thread created below, at and above the main thread's priority.
NAME=ppu_issue_priority
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
