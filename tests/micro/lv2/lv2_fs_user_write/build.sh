#!/bin/bash
# Build the lv2_fs_user_write probe: which directories a process without
# root permission may create a file in. Signed as a retail title is
# (control_flags1 0).
NAME=lv2_fs_user_write
export CGOV_PS3_CTRL_FLAGS1=0 CGOV_PS3_RESULT_IN_USRDIR=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
