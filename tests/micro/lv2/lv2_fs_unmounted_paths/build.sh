#!/bin/bash
# Build the lv2_fs_unmounted_paths probe: what sys_fs_open and sys_fs_opendir answer for a path
# on a mounted device, an unmounted device, a root no device has, and the process-relative roots.
NAME=lv2_fs_unmounted_paths
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
