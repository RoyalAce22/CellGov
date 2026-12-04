#!/bin/bash
# Build the ppu_lwz_lwz_pair probe: the 64-bit registers two adjacent
# lwz loads leave.
NAME=ppu_lwz_lwz_pair
. "${COMMON:-/src/../common}/build_microtest.sh"
