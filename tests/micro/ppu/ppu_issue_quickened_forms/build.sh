#!/bin/bash
# Build the ppu_issue_quickened_forms probe: timed PPU loops of no-op and
# compare-and-branch forms, each timed with mftb.
NAME=ppu_issue_quickened_forms
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
