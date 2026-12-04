#!/bin/bash
# Build the ppu_issue_stmw_words probe: timed loops of a store multiple by
# its word count, alone and with independent work after it, each timed
# with mftb.
NAME=ppu_issue_stmw_words
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
