# bureau42 herdr plugin

Opens the Inbox as an overlay (`b42 inbox tui`). Not run by any test; the
owner checks it on screen.

Needs `b42` on `PATH` and `B42_DATABASE_URL` set where herdr runs.

Link the plugin (once):

```sh
herdr plugin link herdr/plugin
```

Bind `prefix+i` in `~/.config/herdr/config.toml`:

```toml
[[keys.command]]
key = "prefix+i"
type = "plugin_action"
command = "bureau42.open-inbox"
description = "bureau42 Inbox"

[ui.toast]
delivery = "herdr"
```

`b42 inbox add` shows a toast with `herdr notification show` when
`HERDR_SOCKET_PATH` is set. Toasts need `[ui.toast] delivery = "herdr"`.
