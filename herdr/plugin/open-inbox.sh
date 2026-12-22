#!/bin/sh
# Action: what prefix+i runs. Overlays open over the active pane, so no --workspace.
exec "$HERDR_BIN_PATH" plugin pane open --plugin bureau42 --entrypoint inbox --placement overlay --focus
