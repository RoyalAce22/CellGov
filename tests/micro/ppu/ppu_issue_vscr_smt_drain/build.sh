#!/bin/bash
# Build the ppu_issue_vscr_smt_drain probe: load and store chains beside a
# sibling thread of an mtvscr and seven vaddubm whose own rate the probe
# counts without a time base.
NAME=ppu_issue_vscr_smt_drain
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
