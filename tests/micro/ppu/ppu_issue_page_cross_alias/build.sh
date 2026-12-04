#!/bin/bash
# Build the ppu_issue_page_cross_alias probe: the line a load or store
# prices for its bytes on the next page, when that page maps to another
# effective address's real page.
NAME=ppu_issue_page_cross_alias
. "${COMMON:-/src/../../support/common}/build_microtest.sh"
