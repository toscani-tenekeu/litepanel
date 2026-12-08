#!/bin/sh
# Runs the regular installer with the binary from this package. It also runs on
# upgrades, which updates the panel and keeps all data.
LP_YES=1 LP_BINARY=/usr/lib/litepanel/litepanel bash /usr/share/litepanel/install.sh
