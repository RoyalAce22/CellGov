#!/bin/bash
# Build the ppu_ldu_ldu_pair probe: what two adjacent ldu loads leave,
# on one base, on two bases, with aliased targets, and after a branch
# over the first.
NAME=ppu_ldu_ldu_pair
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
