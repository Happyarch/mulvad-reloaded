#!/bin/sh
export NODE_ENV=production
export MULLVAD_DISABLE_UPDATE_NOTIFICATION=1
export MULLVAD_PATH=/usr/lib/mullvad-reloaded
exec /usr/bin/electron42 /usr/lib/mullvad-reloaded/app.asar "$@"
