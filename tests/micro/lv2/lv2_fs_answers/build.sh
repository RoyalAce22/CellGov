#!/bin/bash
# Build the lv2_fs_answers probe: what the file-system calls answer on success paths under /dev_hdd0/tmp.
NAME=lv2_fs_answers
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
