#!/bin/bash
# Build the ppu_issue_viq_spaced probe: a loop of addi beside a sibling
# whose rounds run N dependent fdiv, K addi after each, and then 256 addi.
NAME=ppu_issue_viq_spaced
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
