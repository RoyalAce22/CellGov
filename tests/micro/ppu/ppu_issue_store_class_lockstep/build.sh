#!/bin/bash
# Build the ppu_issue_store_class_lockstep probe: timed store-miss runs
# that start in lock step with one store miss of a sibling thread, in the
# main thread's L2 congruence class or in another.
NAME=ppu_issue_store_class_lockstep
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
