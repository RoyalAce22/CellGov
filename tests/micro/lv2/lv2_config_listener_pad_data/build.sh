#!/bin/bash
# Build the lv2_config_listener_pad_data probe: whether a game process may register a pad-manager config listener with the 26-byte buffer vsh sends.
NAME=lv2_config_listener_pad_data
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
