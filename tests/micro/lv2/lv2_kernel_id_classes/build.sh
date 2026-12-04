#!/bin/bash
# Build the lv2_kernel_id_classes probe: the ids a cond, an event port and an lwcond take, and the id a mutex takes in a freed slot.
NAME=lv2_kernel_id_classes
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
