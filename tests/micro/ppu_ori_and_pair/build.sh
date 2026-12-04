#!/bin/bash
# Build the ppu_ori_and_pair probe: the registers and CR0 an ori then an
# and leave.
NAME=ppu_ori_and_pair
. "${COMMON:-/src/../common}/build_microtest.sh"
