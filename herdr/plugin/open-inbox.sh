#!/bin/sh
# Action: what prefix+i runs. One Inbox overlay at a time: focus the pane
# titled "b42 Inbox" when there is one, else open it. Overlays open over the
# active pane, so no --workspace.
# ASSUMPTION: `pane list` prints compact JSON with "pane_id" before "label"
# (as the daemon's pane manager reads it) and `pane focus <pane_id>` exists.
id=$("$HERDR_BIN_PATH" pane list 2>/dev/null | tr -d '\n' |
  sed -n -E 's/.*"pane_id" *: *"([^"]*)" *, *"label" *: *"b42 Inbox".*/\1/p')
if [ -n "$id" ]; then
  "$HERDR_BIN_PATH" pane focus "$id" && exit 0
fi
exec "$HERDR_BIN_PATH" plugin pane open --plugin bureau42 --entrypoint inbox --placement overlay --focus
