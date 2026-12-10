#!/bin/bash
# Build the ppu_store_rodata_top_tail probe: a store into the 64 KiB page of
# the process's read-only data segment when no segment lies above it. The
# start file is the shared one with its stack-end word in the initialized
# data segment, so the link has no uninitialized data segment.
NAME=ppu_store_rodata_top_tail
CRT0=/src/ppu/crt0.S
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
