#!/bin/bash
# Build the lv2_destroy_parked probe: destroying each sync object while
# another thread is parked on it.
NAME=lv2_destroy_parked
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
