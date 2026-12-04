#!/bin/bash
# Build the lv2_config_event_read probe: the buffer sizes sys_config_get_service_event accepts for a pad-manager event.
NAME=lv2_config_event_read
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
