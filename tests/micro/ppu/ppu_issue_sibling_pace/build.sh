#!/bin/bash
# Build the ppu_issue_sibling_pace probe: timed barriers and misses on
# one PPE thread beside a sibling whose dcbf misses come at four paces,
# or that streams misses, started before or after the main thread.
NAME=ppu_issue_sibling_pace
PPU_CFLAGS=-mcpu=cell
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
