#!/bin/bash
# Build the ppu_lbz_lbz_pair probe: the 64-bit registers two adjacent
# lbz loads leave.
NAME=ppu_lbz_lbz_pair
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
