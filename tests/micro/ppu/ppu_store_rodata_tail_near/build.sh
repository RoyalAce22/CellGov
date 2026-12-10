#!/bin/bash
# Build the ppu_store_rodata_tail_near probe: a store into the 64 KiB page of
# the process's read-only data segment, past the segment's end.
NAME=ppu_store_rodata_tail_near
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
