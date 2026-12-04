#!/bin/bash
# Build the ppu_issue_vscr_smt_runs probe: what a chain of independent
# vaddubm costs an iteration beside a sibling whose vector work waits
# behind its own mtvscr, every run recorded.
NAME=ppu_issue_vscr_smt_runs
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
