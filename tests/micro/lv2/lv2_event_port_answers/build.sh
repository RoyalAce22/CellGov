#!/bin/bash
# Build the lv2_event_port_answers probe: event port create types, IPC connect, send to an unconnected port and to a full queue, destroy of a connected port, and a tryreceive batch larger than the queue holds.
NAME=lv2_event_port_answers
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
