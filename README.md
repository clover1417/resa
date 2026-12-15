# Rei

Rei filters ads and trackers for applications that use the system proxy on Linux and Windows. The Go process `rei-core` handles filtering. The Qt Quick application `rei` controls it and displays the activity log.

![Overview with sample traffic](docs/overview.png)

Select the **Blocked** counter to open blocked requests in Activity. Each request shows the matching rule and list. **Allow domain** writes an exception to Rules, where you can edit or remove it.

**Recent requests** shows up to 30 requests. Each row shows the result next to its domain. Choose **Blocked** above the rows to see recent blocks or **All** to clear the filter. In a narrow window, use the dropdown. Select a row for the full URL and matching rules. **View all** opens Activity, where you can search a longer history. Incoming requests leave the row you are reading in place.

[User guide](docs/usage.md) · [Hướng dẫn tiếng Việt](docs/usage.vi-VN.md) · [Filter syntax](docs/external/how-to-rules.md) · [Cú pháp quy tắc](docs/external/how-to-rules.vi-VN.md)

## Linux

Use Go 1.27.3 or later, a C++20 compiler, Make, CMake 3.24 or later, Ninja and Qt 6.8 or later. Install Qt Quick, Quick Controls, Widgets, Network, DBus, SVG and Test, with the QML modules for Dialogs, Layouts and Shapes. Install the Qt image formats plugin for WebP pictures.

```sh
make
make install
```

The default prefix is `~/.local`. The installer places both executables in `bin` and registers an application menu entry and icon. Launch **Rei** from the application menu. The options `--start` and `--hidden` start filtering and request tray-only startup, respectively.

## Windows x64

Extract the entire Windows archive to a permanent folder. Run **rei.exe** and keep **rei-core.exe**, the DLLs and the plugin directories beside it. Settings are in `%LOCALAPPDATA%\Rei\Config`. The option to start at sign-in uses the current path to the executable.

To build from source, open a Qt 6 x64 developer prompt with the C++ toolchain for that Qt kit, Go, CMake, Ninja and windeployqt on PATH. Install Qt SVG and Qt Image Formats alongside the Quick components. Run:

```bat
scripts\build-windows.cmd
```

The script builds both executables and deploys the Qt runtime to `build\windows\app`. The Windows core uses a per-user named pipe. It leaves an existing manual proxy or proxy script in place and removes its own script only while the URL still matches.

## Keyboard, movement and pictures

`Ctrl+K` opens the command menu. `Tab` and `Shift+Tab` cycle through the pages. `Ctrl+1` through `Ctrl+5` jump to a page, and `Ctrl+Space` toggles protection. Click the red switch or its **Turn on protection** or **Turn off protection** label. You can also drag the handle up to **ON** or down to **OFF**.

DNS and app routing can change while protection stays on. New lookups use the selected DNS resolver. New connections use the updated routing policy.

Move the pointer across the skyline to shift the foreground and distant hills. The sun sinks as the train parks and rises when protection resumes. Clouds drift across the ridge, and shooting stars cross the night sky. The tower flashes when Rei blocks a request. The light and dark themes have different skies and share a fixed paper grain.

Hover over the four counters to lift the crossing gate, move the tram, spin the percentage sign or fan out the tickets. Select a counter to open the corresponding requests or filter lists. You can change tabs again while the previous transition is still playing.

In **Settings**, turn on **Reduce motion** to switch pages instantly, keep the illustrations still and pause animated pictures. The skyline and pictures also pause while the window is inactive.

In **Settings > Show custom picture**, choose a WebP, GIF or PNG for each protection state. Adjust the size and frame or turn off **Play animations** to pause just the picture. Rei remembers file locations locally. Use the reset arrow to switch back to `on.webp` and `off.webp` in the picture folder. Files ending in `.gif` or `.png` work there too.

The interface bundles [Geist](ui/fonts/OFL-Geist.txt), [JetBrains Mono](ui/fonts/JetBrainsMono-OFL.txt), [Departure Mono](ui/fonts/DepartureMono-LICENSE.txt), [Departure Mono Viet](ui/fonts/OFL-DepartureMonoViet.txt) from [vietfont](https://github.com/tinhtute/vietfont/tree/f941213b02911b54c521253e15c5cc4afca35168/fonts/departure-mono-viet) and icons adapted from [Lucide](https://lucide.dev/license).

## Protection

Starting protection sets the desktop proxy and uses a local certificate authority to filter HTTPS. A fresh installation may request permission to install the certificate. If a browser uses a separate trust database, install the NSS tools providing `certutil`. To remove the certificate, stop protection and use Settings or run `rei-core --uninstall-ca` after quitting the application.

On desktops with a system tray, closing the window releases the window process and keeps protection running. Choose Quit to stop the proxy and exit. Without a tray, closing the window quits the application. The tray uses StatusNotifierItem when the desktop provides a host. Qt Quick uses its software renderer.

## Linux profile and migration

| Location | Contents |
| --- | --- |
| `$XDG_CONFIG_HOME/rei` | Settings and migration history |
| `$XDG_DATA_HOME/rei` | Local CA and logs |
| `$XDG_CACHE_HOME/rei/filters` | Downloaded filter lists and expiration data |
| `$XDG_CONFIG_HOME/autostart/Rei-autostart.desktop` | Login launcher |
| `$XDG_RUNTIME_DIR/rei.sock` | Core RPC socket |
| `$XDG_RUNTIME_DIR/rei-ui.sock` | Desktop activation socket |

The config, data and cache roots default to `~/.config`, `~/.local/share` and `~/.cache`. The runtime directory must be private and absolute.

On the first launch without a Rei configuration, the core copies the existing Zen settings, CA, key and filter cache from the corresponding `zen` directories. It reuses the installed CA and remembers its original trust-store name for removal. An enabled `Zen-autostart.desktop` pointing to `zen` or `zen-qt` is replaced with the Rei launcher. Later launches use the Rei profile independently.

## Tests and measurements

`make test` runs Go, proxy integration and desktop tests. They use temporary home and XDG directories, stub desktop and certificate tools, and loopback servers. The Linux integration tests require Bash, Python 3, OpenSSL, dbus-run-session and Linux procfs. `make ui-shots` saves 64 page screenshots and a command menu screenshot to `build/shots`, covering the main pages and onboarding in English and Vietnamese, light and dark, at 480x600 and 900x700.

```sh
scripts/isolated go test -race ./...
scripts/measure-rss build/bin/rei-core /path/to/filter/cache
scripts/compare-matcher /path/to/filter/cache
```

The RSS test serves copies of the cached lists from a local fixture and toggles one extra local list eight times. Omit the cache path to use synthetic rules. The matcher comparison runs 100,000 generated requests against the current code and a temporary archive of the original matcher at revision `6a3ff0f`. It requires that revision in the local Git history. Neither command changes the supplied cache.

## License

[MIT](LICENSE). See [third-party notices](COPYING.md).
