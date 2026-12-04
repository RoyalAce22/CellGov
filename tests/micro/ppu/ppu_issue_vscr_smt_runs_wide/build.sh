#!/bin/bash
# Build the ppu_issue_vscr_smt_runs_wide probe: what a chain of
# independent vaddubm costs an iteration beside a sibling of an mtvscr and
# 3 or 15 vaddubm, every run recorded.
NAME=ppu_issue_vscr_smt_runs_wide
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
