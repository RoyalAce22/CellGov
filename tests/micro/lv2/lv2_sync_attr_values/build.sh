#!/bin/bash
# Build the lv2_sync_attr_values probe: the sync attribute enumerants
# and block layouts, swept one field at a time.
NAME=lv2_sync_attr_values
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
