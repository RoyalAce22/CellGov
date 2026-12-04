#!/bin/bash
# Build the ppu_issue_fdiv_sibling_forms probe: a timed loop beside a
# sibling of fdiv rounds, in the forms the ppu_issue_mix_switch probe
# differs from ppu_issue_shared by.
NAME=ppu_issue_fdiv_sibling_forms
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
