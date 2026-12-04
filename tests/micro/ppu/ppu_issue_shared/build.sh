#!/bin/bash
# Build the ppu_issue_shared probe: timed PPU chains beside a
# sibling thread running one long-running instruction class.
NAME=ppu_issue_shared
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
