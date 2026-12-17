#!/bin/bash
# Build the ppu_issue_derat_shared probe: whether the other PPE thread's
# data ERAT entries take the ways of a class from this thread's entries.
NAME=ppu_issue_derat_shared
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
