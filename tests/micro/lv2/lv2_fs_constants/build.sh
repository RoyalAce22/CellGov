#!/bin/bash
# Build the lv2_fs_constants probe: the open-flag bits, the path and
# name limits and the record sizes of the file-system calls.
NAME=lv2_fs_constants
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
