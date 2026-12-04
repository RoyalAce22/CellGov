#!/bin/bash
# Build the ppu_issue_sibling probe: timed chains beside a
# sibling thread whose own rate the probe counts without a time base.
NAME=ppu_issue_sibling
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
