#!/bin/bash
# Build the spu_group_root_types_user probe: spu_group_root_types'
# program, signed as a retail title is (control_flags1 0, no root
# permission), so the console answers as it does for a game.
NAME=spu_group_root_types_user
export CGOV_PS3_CTRL_FLAGS1=0 CGOV_PS3_RESULT_IN_USRDIR=1
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
