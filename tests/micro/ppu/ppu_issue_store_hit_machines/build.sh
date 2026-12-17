#!/bin/bash
# Build the ppu_issue_store_hit_machines probe: the loops of
# ppu_issue_store_miss_machines with the flush on lines the stores do
# not write, so each store finds its line in the L2.
NAME=ppu_issue_store_hit_machines
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
