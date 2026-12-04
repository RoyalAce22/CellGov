#!/bin/bash
# Build the ppu_cmpd_nor_pair probe: what an adjacent cmpd and nor leave,
# with each compare result, an aliased nor target, XER[SO] set, and after
# a branch over the cmpd.
NAME=ppu_cmpd_nor_pair
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
