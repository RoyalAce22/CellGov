#!/bin/bash
# Build the lv2_fs_path_limit probe: where sys_fs_stat stops taking a
# long path.
NAME=lv2_fs_path_limit
. "${COMMON:-/src/../common}/build_microtest.sh"
