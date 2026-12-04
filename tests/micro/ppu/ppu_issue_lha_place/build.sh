#!/bin/bash
# Build the ppu_issue_lha_place probe: timed chains beside a microcoded
# sibling whose loop sits at one of eight line offsets.
NAME=ppu_issue_lha_place
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
