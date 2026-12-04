#!/bin/bash
# Build the lv2_memory_constants probe: the sizes, alignments, granules
# and flag words the memory and mmapper calls accept.
NAME=lv2_memory_constants
. "${COMMON:-/src/../common}/build_microtest.sh"
