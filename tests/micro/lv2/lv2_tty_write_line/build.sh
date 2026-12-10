#!/bin/bash
# Build the lv2_tty_write_line microtest: the smallest complete life of a
# PPU program -- start, one sys_tty_write (403) of a text line to the
# console channel, and a zero return from main through sys_process_exit.
NAME=lv2_tty_write_line
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
