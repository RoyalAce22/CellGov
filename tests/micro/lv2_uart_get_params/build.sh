#!/bin/bash
# Build the lv2_uart_get_params probe: sys_uart_get_params, the one read-only UART call, from a game process.
NAME=lv2_uart_get_params
. "${COMMON:-/src/../common}/build_microtest.sh"
