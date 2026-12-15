# Installing and updating Resa

[Back to the README](../README.md) · [Using Resa](usage.md) · [Developer guide](development.md)

## Linux dependencies

The Rust CLI and filter need stable Rust with Cargo, a C compiler, CMake and Make. For the desktop, add a C++20 compiler, CMake 3.24+, Ninja and Qt 6.8+. The Qt build needs Quick, Quick Controls, Widgets, Network, Test, DBus and SVG. The window loads the QML modules for Dialogs, Layouts and Shapes. Install Qt Image Formats for WebP pictures.

On Arch Linux, these packages cover the build, desktop integration and certificate tools:

```sh
sudo pacman -S --needed git rust gcc make cmake ninja qt6-base qt6-declarative qt6-svg qt6-imageformats glib2 polkit nss ca-certificates-utils
```

KDE Plasma needs `kwriteconfig6` and `kreadconfig6` from `kconfig`, or the version 5 tools. GNOME and Xfce use `gsettings`. On KDE, Resa also writes the GNOME proxy settings for browsers that read them.

## Linux installation

```sh
git clone https://github.com/clover1417/resa.git
cd resa
make install-cli
"$HOME/.local/bin/resa"
```

Run `make install` for the desktop, launcher and icon as well. Start it with `"$HOME/.local/bin/resa" gui`. Both builds install under `~/.local`. For a different location use an absolute prefix, for example `make install PREFIX="$HOME/apps/resa"`. Add its `bin` directory to your shell's `PATH` to use the short commands.

Run `make core` to build `build/bin/resa` and `build/bin/resa-core` without installing. Running `make` also builds `build/bin/resa-desktop`. You can copy the two terminal binaries together to another compatible Linux system. [Config and controls](terminal.md)

To update a checkout, choose **Quit Resa** first. From the same directory, run `git pull --ff-only` and repeat your original install command with the same prefix. Start Resa from the application menu. Your settings live outside the build directory.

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
build\windows\app\resa.exe
```

The script runs `windeployqt` and puts the files in `build\windows\app`. Move the entire directory to its final location before enabling startup at sign-in. If you move it later, turn startup off and back on to update the saved path.

To update, quit Resa and replace the application directory with the complete new build. Settings live in `%LOCALAPPDATA%\Resa\Config`.

## First launch

In the terminal, press `Space` or use `resa on`. If you installed the desktop, you can start from its welcome screen instead.

Choose your language, review the filter lists and select **Turn on protection**. **Finish** takes you to Overview with protection off. The first start can take longer while Resa downloads the lists and sets up its local certificate authority.

Resa asks the desktop to use a proxy auto-configuration (PAC) script. The script tells compatible applications which requests to send to the local proxy. Applications with their own network settings may need **Use system proxy** enabled. If the desktop cannot apply the script, you can set an individual app's HTTP and HTTPS proxy to the `127.0.0.1` address and port shown in Overview. Set a fixed **Proxy port** in Settings first, since `0` picks a new port at startup. Clear a manual setting before quitting Resa.

On Windows, an existing manual proxy or proxy script can prevent startup. Check **Settings > Network & internet > Proxy** before changing anything. If you need that proxy for work, keep it in place.

## Importing an older Linux profile

Quit the previous app before starting Resa. If Resa finds a compatible profile and has no `config.json` of its own, it copies the settings, local CA files and filter cache. It reuses the installed certificate and remembers its name for removal. If the old app was set to start at login, Resa replaces its launcher. Later edits to either profile stay separate.

## Where files live

| Linux path | Contents |
| --- | --- |
| `~/.config/resa/resa.conf` | Optional [manual settings](terminal.md#edit-resaconf) |
| `~/.config/resa/config.json` | Saved desktop settings, lists and personal rules |
| `~/.local/share/resa/` | Certificate files, logs and the picture folder |
| `~/.cache/resa/filters/` | Downloaded lists and expiry data |
| `~/.config/autostart/Resa-autostart.desktop` | Optional login launcher |
| `$XDG_RUNTIME_DIR/resa.sock` | Local connection to the core |
| `$XDG_RUNTIME_DIR/resa-ui.sock` | Activation of an existing desktop instance |

Resa respects `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and `XDG_CACHE_HOME`. The runtime directory must be private and absolute. On Windows, Resa uses `%LOCALAPPDATA%\Resa` and communicates over a per-user named pipe.

## Removing Resa

Disable startup at login. Turn protection off. In **Settings > Local certificate**, choose **Uninstall CA** and confirm. Then choose **Quit Resa**. Closing the window can leave the tray running.

If you use the CLI alone, run `resa quit` first. With the core closed, run `"$HOME/.local/bin/resa-core" --uninstall-ca` on Linux or `resa-core.exe --uninstall-ca` from the Windows application folder. Do this before removing the program or its profile.

On Windows, remove the folder you extracted. On Linux, a default `make install` writes these files:

```text
~/.local/bin/resa
~/.local/bin/resa-core
~/.local/bin/resa-desktop
~/.local/share/applications/resa.desktop
~/.local/share/icons/hicolor/scalable/apps/resa.svg
```

Remove those files to uninstall the application. Keep the profile if you want your personal rules back after reinstalling.
