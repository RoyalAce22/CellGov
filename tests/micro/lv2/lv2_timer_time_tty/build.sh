#!/bin/bash
# Build the lv2_timer_time_tty probe: the timer sleeps, the time queries, timer create and destroy, and sys_tty_write on a bad buffer and a null length pointer.
NAME=lv2_timer_time_tty
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
