#!/bin/bash
# Build the ppu_lis_ori_pair probe: the 64-bit register lis then ori
# leaves, and a branch over the lis into the ori.
NAME=ppu_lis_ori_pair
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
