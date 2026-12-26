#!/bin/bash
# Build the lv2_rsx_context_iomap_512mb hardware probe: which mappings
# sys_rsx_context_iomap (672) makes in a game's own RSX context with an
# I/O window of 512 MB.
NAME=lv2_rsx_context_iomap_512mb
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
