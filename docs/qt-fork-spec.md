# Zen Qt: fork specification

## Goal

Turn this fork of Zen into a faster, better Linux desktop app with a completely new UI. Keep the Go filtering and proxy engine. Replace Wails, WebKitGTK and React with a native Qt 6 / Kirigami (QML + C++) UI.

Target machine: CachyOS, KDE Plasma 6, Wayland, Qt 6.12, Kirigami 6.32, Go 1.27, CMake 4.5. macOS and Windows are out of scope; do not spend effort on them.

## Architecture

- `cmd/zen-core`: headless Go daemon. No GTK, WebKit or Wails. Owns the proxy, filters, system proxy settings, config, certificates, autostart and tray-independent state.
- IPC: newline-delimited JSON-RPC 2.0 on a Unix socket at `$XDG_RUNTIME_DIR/zen-qt.sock`, mode 0600. No TCP listener for control. Events are JSON-RPC notifications.
- `ui/`: Qt 6 app, binary `zen-qt`, built with CMake. Starts `zen-core` when it is not running, reconnects when it restarts, and owns the tray icon (`QSystemTrayIcon`).
- Closing the window destroys the QML scene so an idle tray app stays small. Quit from the tray stops the proxy, then both processes.
- Flags `--start` and `--hidden` keep their meaning. A second launch raises the running window.
- Delete `frontend/`, `wails.json` and the Wails dependency once nothing uses them.

## Compatibility

- Read and write the same `~/.config/zen/config.json` and use the same data directory and CA, so an installed certificate and the user's lists, rules and settings keep working.
- Refuse to start the proxy, with a clear message, when the system proxy already points at another live Zen instance.
- Self-update must be removed or disabled: it would replace the fork with upstream Zen.

## Feature parity

Every feature of the old UI in `frontend/src` and every method the Go side bound to it must exist in the new app: start and stop, proxy hotkey, request log, filter lists (toggle, add, remove, import, export), custom rules, first-run intro with regional lists, language (reuse the JSON translations), theme, autostart, DNS over HTTPS settings and status banner, proxy port, PAC port, ignored hosts, per-app routing, CA key storage, uninstall CA, export logs, export debug data, version and links.

Write `docs/qt-parity.md` as a table: old feature, where it is now, how it was checked.

## UI

A new design, not a port of the old one.

- Kirigami, resizable window, follows the system colour scheme, usable by keyboard.
- Overview: one large protection switch, state, counts of requests seen and blocked this session, DNS status.
- Activity: live request log with search, a blocked-only filter, and an action to allow a domain.
- Filters: search, grouped by category, toggle, add by URL, remove, import, export.
- Rules: monospace editor that saves as you type.
- Settings: grouped, with short explanations.
- Regional lists in the intro come from `QLocale::system().uiLanguages()`.
- No layout overlap or clipped text at 480x600 or at 1280x800, in English and Vietnamese.

## Bugs and quirks to fix

Each fix needs a test that fails before it, where a test is possible.

1. Lists and rules cannot be edited while the proxy runs. Apply changes live: rebuild the filter in the background and swap it atomically, keeping ports and open connections. Coalesce rapid toggles (upstream issue #575).
2. A crash or kill leaves the system proxy pointing at a dead PAC server. Clear the proxy on SIGINT, SIGTERM and SIGHUP, and clean a stale Zen entry on the next start.
3. The log shows `error removing JS constant for "https://www.youtube.com/watch?v=..."`: `parse JS: unexpected : in expression`. Find the cause and fix it.
4. The log shows repeated `error finding request process: find pid by IP parameters: find pid: process not found`. Find the cause and fix it.
5. The running upstream app uses about 405 MB RSS in its main process (plus about 120 MB of WebKit processes). Reduce core memory after the filter build and measure before and after.
6. The request log must be a bounded buffer in the core, so a window opened later shows recent activity.
7. Upstream starts the proxy one second after UI startup as a workaround. `--start` must work without timing guesses.
8. On the untouched upstream commit, on this machine, `internal/proxy` fails `TestMirroredHelloMatchesClient` and `TestProxyMirrorsClientHello` (the log says `falling back to Go's hello: ... tls: invalid server key share`). Every other `internal/` test passes. Find the root cause and fix the code, not the assertion.
9. Look for more bugs in the code you keep. Report each with file and line, and fix the ones you can prove with a test. Do not report style issues as bugs.

## Build and install

- `make` builds both binaries into `build/bin/`.
- `make test` runs the Go tests and the UI tests.
- `make ui-shots` renders every page offscreen to PNG files in `build/shots/`, at 480x600 and 1280x800, in `en-US` and `vi-VN`, using a fake core with sample data.
- `make install` installs into `~/.local` with a desktop entry and icon. Do not run `make install`.

## Done means

- `go vet ./...` and `go test ./...` pass.
- The UI builds with no compiler warnings from project code and loads every page with no QML warnings.
- An end-to-end test starts `zen-core` in a temporary home with stubbed `kwriteconfig6`/`gsettings`, starts the proxy, sends requests through it (a blocked one and an allowed one), toggles a list while running, and stops cleanly.
- `docs/qt-fork.md` describes the architecture, build, the bugs fixed with their test names, measured memory, and everything not done or not verified. State failures plainly.
