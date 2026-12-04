#!/bin/bash
# Build the ppu_lbzu_cmpwi_pair probe: what lbzu then a compare against
# zero leaves, and a branch over the lbzu into the compare.
NAME=ppu_lbzu_cmpwi_pair
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
