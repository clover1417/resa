# Resa in the terminal

[Install](../README.md#install) · [Tiếng Việt](terminal.vi-VN.md) · [Rule syntax](external/how-to-rules.md)

Run `resa` in a terminal. Press **Space** to start the proxy. The train sets off when protection is on. On first use, the desktop may ask for permission to install the local HTTPS certificate.

![Resa in Konsole, from the first blocked request to a live configuration change](terminal.gif)

I blocked my own player. At least the ad blocker works.

Press **B** to see blocks. Select `player.js` with the arrow keys and press **Enter**. The line at the bottom shows the matching rule and the list it came from. Use **Left** and **Right** to read a long rule or see other matches.

The selection stays on that request as new ones arrive, until it leaves the log. **Page Up** and **Page Down** move by one screen. **Home** jumps to the newest request and **End** to the oldest. Close details with **Enter** and press **Home** to follow incoming requests again. **Tab** and **Shift+Tab** switch between activity and personal rules.

## Edit resa.conf

Press **E** or run `resa config edit`. Resa opens `$VISUAL`, then `$EDITOR` if needed, with `vi` as the fallback, or Notepad on Windows. You can also open the file directly:

```sh
resa config init
resa config
```

The first command creates a commented [example](../core/resa.conf) and leaves an existing file alone. The second prints its path, normally `~/.config/resa/resa.conf` on Linux. If you set `XDG_CONFIG_HOME`, look under `$XDG_CONFIG_HOME/resa`.

The root certificate and the custom pictures have no keys in this file. To remove the certificate together with the proxy and startup settings, run `resa cleanup`. Pick pictures in the desktop app.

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

Save and reload the page. The player works on `lesson.example`. The ad still gets a 403. Resa watches the file and swaps in the new rules while the proxy keeps listening. Press **R** to reload immediately. `resa config check` checks TOML, keys and value types.

Each key takes precedence over the corresponding desktop setting. **Arrays replace the whole list.** Check `resa rules` and `resa lists` before setting either. Delete the key to get your desktop value back. If a live edit fails validation, the running core keeps the last valid settings. Restart protection after changing `port`, `pac_port` or `ignored_hosts`.

For a still header set `motion = false`. Use `RESA_NO_IMAGES=1 resa` to draw the same artwork with colored cells. Resa also uses that mode inside tmux.

## Launch an app through Resa

On Hyprland and other desktops without automatic proxy setup, start protection and launch an app that reads proxy environment variables:

```sh
resa on
resa run curl https://example.org/
```

The command passes the current PAC URL and HTTP and HTTPS proxy addresses to the new process and its children. Your shell stays unchanged. Existing proxy exclusions still apply. For Chrome, exit all browser processes first, then use `resa run google-chrome-stable`. An existing instance keeps its original settings.

If you restart protection with automatic ports, relaunch the app so it picks up the new addresses. Close the app before turning protection off.

## From a shell script

```sh
resa on
resa status --json
resa log --json
resa off
```

`resa status` shows the proxy address and DNS resolver while protection is on. If the core is closed, `resa log --json` returns `[]`. Neither command starts the core.

Use `resa autostart on` to start protection at login. A terminal-only installation starts the core in the background. With the desktop installed, Resa also starts the tray when available. Run `resa autostart` to check the setting or `resa autostart off` to remove the login launcher.

`resa --help` lists every command, and `resa-core --help` lists the flags of the background process.

**Q** closes the terminal view. `resa off` stops filtering and restores the previous proxy settings. `resa quit` ends the standalone core. With the tray open, use **Quit Resa** in the desktop menu.
