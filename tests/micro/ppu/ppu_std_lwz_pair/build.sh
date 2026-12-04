#!/bin/bash
# Build the ppu_std_lwz_pair probe: the registers and memory an adjacent
# std off r1 and lwz leave.
NAME=ppu_std_lwz_pair
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
