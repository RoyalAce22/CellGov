#!/bin/bash
# Build the ppu_issue_page_cross_waits probe: whether a load across a
# page boundary waits for a flush or a touch of its next page's real
# line still in flight.
NAME=ppu_issue_page_cross_waits
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
