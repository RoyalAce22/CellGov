#!/bin/bash
# Build the lv2_mmapper_remap probe: whether a shared-memory segment keeps its contents across an unmap and a later map.
NAME=lv2_mmapper_remap
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
