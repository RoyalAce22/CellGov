#!/bin/bash
# Build the ppu_two_threads_disjoint_writes microtest (no SPU
# program, just a single PPU ELF).
NAME=ppu_two_threads_disjoint_writes
. "${COMMON:-/src/../common}/build_microtest.sh"
