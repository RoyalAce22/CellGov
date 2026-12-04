#!/bin/bash
# Build the lv2_mmapper_map_64k probe: the mmapper map, search and unmap answers a game process gets in an area of 64 KiB pages.
NAME=lv2_mmapper_map_64k
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
