#!/bin/bash
# Build lv2_process_object_counts: how the per-class object counts of
# sys_process_get_number_of_object move as single kernel objects are
# created and destroyed, and what _sys_process_get_paramsfo (30)
# returns.
NAME=lv2_process_object_counts
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
