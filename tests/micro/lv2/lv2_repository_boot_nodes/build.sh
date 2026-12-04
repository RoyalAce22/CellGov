#!/bin/bash
# Build the lv2_repository_boot_nodes probe: the repository values the
# running kernel read from lv1 at boot, read through the CFW's lv2 peek.
NAME=lv2_repository_boot_nodes
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
