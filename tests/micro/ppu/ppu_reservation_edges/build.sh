#!/bin/bash
# Build the ppu_reservation_edges probe: the store-conditional results
# the architecture leaves undefined.
NAME=ppu_reservation_edges
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
