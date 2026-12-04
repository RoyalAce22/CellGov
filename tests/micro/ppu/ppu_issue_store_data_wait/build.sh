#!/bin/bash
# Build the ppu_issue_store_data_wait probe: timed PPU pairs of a load and
# a store, a store string, a store multiple or an add that reads the
# loaded register or another one.
NAME=ppu_issue_store_data_wait
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
