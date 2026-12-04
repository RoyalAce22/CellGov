#!/bin/bash
# Build the lv2_config_event_consume probe: which sys_config_get_service_event reads consume the event they read.
NAME=lv2_config_event_consume
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
