#!/bin/bash
# Build the lv2_flash_status probe: the status that sys_fs_stat gives for directories of
# /dev_flash below its root, and for directories and files of /dev_flash3.
NAME=lv2_flash_status
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
