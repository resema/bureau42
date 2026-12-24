#!/bin/sh
# Action: what prefix+i runs. One Inbox overlay at a time.
# - A pane labelled "b42 Inbox" that runs the Inbox gets the focus.
# - One that does not is a plain shell that herdr restored after a restart:
#   it is closed.
# - With no live Inbox, a new overlay opens over the active pane (no
#   --workspace).
# herdr 0.9.5 (checked with --help and on a running instance, 2026-12-23):
# `pane list` prints one JSON line, each pane with "label" and "pane_id";
# `pane process-info --pane ID` lists the foreground processes' cmdline;
# `plugin pane focus ID` and `pane close ID` take the id positionally.
H="$HERDR_BIN_PATH"
for id in $("$H" pane list 2>/dev/null | tr '{' '\n' |
  grep '"label":"b42 Inbox"' | sed -n -E 's/.*"pane_id":"([^"]*)".*/\1/p'); do
  if "$H" pane process-info --pane "$id" 2>/dev/null | grep -q '"cmdline":"b42 inbox'; then
    "$H" plugin pane focus "$id" && exit 0
  else
    "$H" pane close "$id" >/dev/null 2>&1
  fi
done
exec "$H" plugin pane open --plugin bureau42 --entrypoint inbox --placement overlay --focus
