#!/bin/bash
# Build the lv2_fs_path_limit_mount probe: where sys_fs_stat stops
# taking a long path under two mount points of different length.
NAME=lv2_fs_path_limit_mount
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
