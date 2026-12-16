# Resa in the terminal

[Install on Linux](build.md#linux-installation) · [Tiếng Việt](terminal.vi-VN.md) · [Rule syntax](external/how-to-rules.md)

Run `resa` in a terminal. Press **Space** to start the proxy. The train sets off when protection is on. On first use, the desktop may ask for permission to install the local HTTPS certificate.

![Resa in Konsole, from the first blocked request to a live configuration change](terminal.gif)

I blocked my own player. At least the ad blocker works.

Press **B** to see blocks. Select `player.js` with the arrow keys and press **Enter**. The line at the bottom tells you which rule caught it and which list supplied it. **Tab** and **Shift+Tab** switch between activity and personal rules.

## Edit resa.conf

Press **E** or run `resa config edit`. Resa opens `$VISUAL`, then `$EDITOR` if needed, with `vi` as the fallback. You can also open the file directly:

```sh
resa config init
resa config
```

The first command creates a commented [example](../core/resa.conf) and leaves an existing file alone. The second prints its path, normally `~/.config/resa/resa.conf`. If you set `XDG_CONFIG_HOME`, look under `$XDG_CONFIG_HOME/resa`.

The root certificate and the custom pictures have no keys in this file. Remove the certificate with `resa-core --uninstall-ca` and pick pictures in the desktop app.

Here's the final configuration from the recording. `lists = []` keeps the little test server independent of downloaded filters. Leave that line out for everyday use.

```toml
dns = "system"
lists = []
rules = [
  "||localhost/ad.js$script",
  "||localhost/player.js$script",
  "@@||localhost/player.js$script,domain=lesson.example",
]
```

Save and reload the page. The player works on `lesson.example`. The ad still gets a 403. Resa watches the file and swaps in the new rules while the proxy keeps listening. Press **R** to reload immediately. `resa config check` checks TOML, keys and value types. It can't tell whether you've just blocked your own player again.

Each key takes precedence over the corresponding desktop setting. **Arrays replace the whole list.** Check `resa rules` and `resa lists` before setting either. Delete the key to get your desktop value back. If a live edit fails validation, the running core keeps the last valid settings. Restart protection after changing `port`, `pac_port` or `ignored_hosts`.

For a still header set `motion = false`. Use `RESA_NO_IMAGES=1 resa` to draw the same artwork with colored cells. Resa also uses that mode inside tmux.

## From a shell script

```sh
resa on
resa status --json
resa log --json
resa off
```

`resa --help` lists every command, and `resa-core --help` lists the flags of the background process.

**Q** closes the terminal view. `resa off` stops filtering and restores the previous proxy settings. `resa quit` ends the standalone core. With the tray open, use **Quit Resa** in the desktop menu.
