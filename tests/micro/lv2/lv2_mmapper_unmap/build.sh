#!/bin/bash
# Build the lv2_mmapper_unmap probe: the mmapper unmap answers a game process gets, and the free answers that depend on what is still mapped.
NAME=lv2_mmapper_unmap
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
