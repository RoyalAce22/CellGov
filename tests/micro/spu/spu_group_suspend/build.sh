#!/bin/bash
# Build the spu_group_suspend probe (SPU thread-group suspend, resume and
# yield in each group state, and a restart of a joined group).
NAME=spu_group_suspend
SPU=c
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
