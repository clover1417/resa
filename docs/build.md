# Installing and updating Rei

[Back to the README](../README.md) · [Using Rei](usage.md) · [Developer guide](development.md)

## Linux dependencies

Rei builds with Go 1.27.3 or newer, a C++20 compiler, Make, CMake 3.24 or newer, Ninja and Qt 6.8 or newer. The Qt build needs Quick, Quick Controls, Widgets, Network, Test, DBus and SVG. The window loads the QML modules for Dialogs, Layouts and Shapes. Install Qt Image Formats for WebP pictures.

On Arch Linux, these packages cover the build, desktop integration and certificate tools:

```sh
sudo pacman -S --needed git go gcc make cmake ninja qt6-base qt6-declarative qt6-svg qt6-imageformats glib2 polkit nss ca-certificates-utils
```

KDE Plasma needs `kwriteconfig6` and `kreadconfig6` from `kconfig`, or the version 5 tools. GNOME and Xfce use `gsettings`. On KDE, Rei also writes the GNOME proxy settings for browsers that read them.

## Linux installation

```sh
git clone https://github.com/clover1417/rei.git
cd rei
make install
"$HOME/.local/bin/rei"
```

The default build uses the indexed Go matcher. To use the [Rust matcher](performance.md) on Linux, install a current stable Rust toolchain with Cargo, keep a C compiler on your path and check that `go env CGO_ENABLED` prints `1`. Use these commands in place of the default build and install:

```sh
make ENGINE=rust test
make ENGINE=rust install
```

Cargo builds a static library. Users of the installed program don't need Cargo. Repeat `ENGINE=rust` when updating, or the next build will use Go. Windows uses Go.

For a different location, pass an absolute path, for example `make install PREFIX="$HOME/apps/rei"`. The launcher records the path at install time. To build without installing, run `make`. The two executables will be in `build/bin`.

To update a checkout, choose **Quit Rei** first. From the same directory, run `git pull --ff-only` and repeat `make install` with the same prefix. Start Rei from the application menu. Your settings live outside the build directory.

## Windows toolchain

Use a Qt 6.8+ desktop kit for x64 with its matching C++20 compiler, Qt Quick, Quick Controls, Widgets, Network, Test, SVG and Qt Image Formats. Open the developer prompt for that kit. With MSVC, use the x64 compiler environment. The Qt kit and compiler need to match.

Run these checks in Command Prompt before building:

```bat
go version
cmake --version
where git ninja qmake windeployqt
```

You need Go 1.27.3+, CMake 3.24+ and Ninja. Check that `qmake` and `windeployqt` come from the same Qt installation. From the repository root:

```bat
scripts\build-windows.cmd
build\windows\app\rei.exe
```

The script runs `windeployqt` and puts the files in `build\windows\app`. Move the entire directory to its final location before enabling startup at sign-in. If you move it later, turn startup off and back on to update the saved path.

To update, quit Rei and replace the application directory with the complete new build. Settings live in `%LOCALAPPDATA%\Rei\Config`.

## First launch

Choose your language, review the filter lists and select **Turn on protection**. **Finish** takes you to Overview with protection off. The first start can take longer while Rei downloads the lists and sets up its local certificate authority.

Rei asks the desktop to use a proxy auto-configuration (PAC) script. The script tells compatible applications which requests to send to the local proxy. Applications with their own network settings may need **Use system proxy** enabled. If the desktop cannot apply the script, you can set an individual app's HTTP and HTTPS proxy to the `127.0.0.1` address and port shown in Overview. Set a fixed **Proxy port** in Settings first, since `0` picks a new port at startup. Clear a manual setting before quitting Rei.

On Windows, an existing manual proxy or proxy script can prevent startup. Check **Settings > Network & internet > Proxy** before changing anything. If you need that proxy for work, keep it in place.

## Importing an older Linux profile

Quit the previous app before starting Rei. If Rei finds a compatible profile and has no `config.json` of its own, it copies the settings, local CA files and filter cache. It reuses the installed certificate and remembers its name for removal. If the old app was set to start at login, Rei replaces its launcher. Later edits to either profile stay separate.

## Where files live

| Linux path | Contents |
| --- | --- |
| `~/.config/rei/` | Settings, personal rules and migration history |
| `~/.local/share/rei/` | Certificate files, logs and the picture folder |
| `~/.cache/rei/filters/` | Downloaded lists and expiry data |
| `~/.config/autostart/Rei-autostart.desktop` | Optional login launcher |
| `$XDG_RUNTIME_DIR/rei.sock` | Local connection to the core |
| `$XDG_RUNTIME_DIR/rei-ui.sock` | Activation of an existing desktop instance |

Rei respects `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and `XDG_CACHE_HOME`. The runtime directory must be private and absolute. On Windows, Rei uses `%LOCALAPPDATA%\Rei` and communicates over a per-user named pipe.

## Removing Rei

Disable startup at login. Turn protection off. In **Settings > Local certificate**, choose **Uninstall CA** and confirm. Then choose **Quit Rei**. Closing the window can leave the tray running.

If the desktop app is already closed, run `"$HOME/.local/bin/rei-core" --uninstall-ca` on Linux or `rei-core.exe --uninstall-ca` from the Windows application folder. Do this before removing the program or its profile.

On Windows, remove the folder you extracted. On Linux, a default `make install` writes these four files:

```text
~/.local/bin/rei
~/.local/bin/rei-core
~/.local/share/applications/rei.desktop
~/.local/share/icons/hicolor/scalable/apps/rei.svg
```

Remove those files to uninstall the application. Keep the profile if you want your personal rules back after reinstalling.
