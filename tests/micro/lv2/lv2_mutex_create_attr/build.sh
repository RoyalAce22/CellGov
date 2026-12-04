#!/bin/bash
# Build the lv2_mutex_create_attr probe: sys_mutex_create with a null
# attribute block and with each attribute word out of range.
NAME=lv2_mutex_create_attr
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
