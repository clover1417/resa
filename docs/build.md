# Installing and updating Resa

[Back to the README](../README.md) · [Using Resa](usage.md) · [Developer guide](development.md)

## Install a package

Most people want the [packages from the README](../README.md#install). Your package manager then updates Resa with everything else. This page is for building it yourself, and for finding or removing what Resa left on your computer.

## Linux dependencies

The Rust CLI and filter need stable Rust with Cargo, a C compiler, CMake and Make. For the desktop, add a C++20 compiler, CMake 3.24+, Ninja and Qt 6.8+. The Qt build needs Quick, Quick Controls, Widgets, Network, Test, DBus and SVG. The window loads the QML modules for Dialogs, Layouts and Shapes. Install Qt Image Formats for WebP pictures.

On Arch Linux, these packages cover the build, desktop integration and certificate tools:

```sh
sudo pacman -S --needed git rust gcc make cmake ninja qt6-base qt6-declarative qt6-svg qt6-imageformats glib2 polkit nss ca-certificates-utils
```

KDE Plasma needs `kwriteconfig6` and `kreadconfig6` from `kconfig`, or the version 5 tools. GNOME and Xfce use `gsettings`. On KDE, Resa also writes the GNOME proxy settings for browsers that read them.

On Debian 13, install current stable Rust separately. For the desktop and proxy, these packages include the QML modules and the SVG image plugin. Without `qt6-svg-plugins` the window can open with missing icons even when the build succeeded.

```sh
sudo apt install git g++ make cmake ninja-build qt6-base-dev qt6-declarative-dev qt6-svg-dev qt6-svg-plugins \
    qt6-image-formats-plugins qt6-qpa-plugins qml6-module-qtcore qml6-module-qtqml qml6-module-qtqml-models \
    qml6-module-qtqml-workerscript qml6-module-qtquick qml6-module-qtquick-window qml6-module-qtquick-controls \
    qml6-module-qtquick-templates qml6-module-qtquick-layouts qml6-module-qtquick-dialogs qml6-module-qtquick-shapes \
    ca-certificates pkexec polkitd libnss3-tools libglib2.0-bin gsettings-desktop-schemas dconf-gsettings-backend
```

On Plasma, add `libkf6config-bin`. For a terminal-only build on Debian 12, omit the Qt packages and Ninja. Build on the oldest distribution you intend to run on. Binaries from a newer system may require a newer glibc.

## Build it on Linux

```sh
git clone https://github.com/clover1417/resa.git
cd resa
make install-cli
"$HOME/.local/bin/resa"
```

Run `make install` for the desktop, launcher and icon as well. Start it with `"$HOME/.local/bin/resa" gui`. Both install under `~/.local`. If you also have the package, remove one of the two, or you'll wonder which one just started. For a different location use an absolute prefix, for example `make install PREFIX="$HOME/apps/resa"`. Add its `bin` directory to your shell's `PATH` to use the short commands.

Run `make core` to build `build/bin/resa` and `build/bin/resa-core` without installing. Running `make` also builds `build/bin/resa-desktop`. Want the result somewhere else? `make BUILD_DIR=build/mine`. You can copy the two terminal binaries together to another compatible Linux system. [Config and controls](terminal.md)

To update a checkout, choose **Quit Resa** first. From the same directory, run `git pull --ff-only` and repeat your original install command with the same prefix. Start Resa from the application menu. Your settings live outside the build directory.

## Build it on Windows

You need Go 1.27.3+, stable Rust, CMake 3.24+, Ninja, Python 3, [Inno Setup 6](https://jrsoftware.org/isinfo.php) for the setup program, Visual Studio 2022 with the C++ tools, and a Qt 6.8+ MSVC kit with Qt Image Formats. Pick x64 or ARM64 and use the same one for all of them.

Open the Visual Studio developer prompt for that processor and check that everything answers:

```bat
go version
cargo --version
cmake --version
where git ninja python qmake windeployqt
```

`qmake` and `windeployqt` have to come from the same Qt installation. Then:

```bat
git clone https://github.com/clover1417/resa.git
cd resa
scripts\build-windows.cmd
build\windows\app\resa-desktop.exe
```

`resa-desktop.exe` is the window and `resa.exe` is the terminal. Move the whole folder to its final place before you turn on startup at sign-in. If you move it later, turn startup off and on again.

`python scripts\native.py windows build\windows\app` turns that folder into the ZIP and the setup program.

## Build it on macOS

You need Go 1.27.3+, stable Rust, CMake 3.24+, Ninja, Python 3, `librsvg` and Qt 6.8+ with Qt Image Formats. Put Qt's `bin` folder on your `PATH`.

```sh
git clone https://github.com/clover1417/resa.git
cd resa
python3 scripts/native.py macos
open build/mac/Resa.app
```

The app is signed for your own computer only. `build/packages` has the archive Homebrew would install.

## First launch

In the terminal, press `Space` or use `resa on`. If you installed the desktop, you can start from its welcome screen instead.

Choose your language, review the filter lists and select **Turn on protection**. **Finish** takes you to Overview with protection off. The first start can take longer while Resa downloads the lists and sets up its local certificate authority.

Resa asks the desktop to use a proxy auto-configuration (PAC) script. The script tells compatible applications which requests to send to the local proxy. Applications with their own network settings may need **Use system proxy** enabled.

If the desktop cannot apply the script, launch a compatible Linux app with [`resa run`](terminal.md#launch-an-app-through-resa). For an app that requires manual setup, set its HTTP and HTTPS proxy to the `127.0.0.1` address and port shown in Overview. Set a fixed **Proxy port** in Settings first, since `0` picks a new port at startup. Clear a manual setting before quitting Resa.

On Windows, an existing manual proxy or proxy script can prevent startup. Check **Settings > Network & internet > Proxy** before changing anything. If you need that proxy for work, keep it in place.

On macOS, Resa writes down the proxy settings of every network connection before it changes them, and puts them back when protection goes off. After a crash it does that the next time it starts. Anything you changed yourself in the meantime stays the way you set it.

## Importing an older Linux profile

Quit the previous app before starting Resa. If Resa finds a compatible profile and has no `config.json` of its own, it copies the settings, local CA files and filter cache. It reuses the installed certificate and remembers its name for removal. If the old app was set to start at login, Resa replaces its launcher. Later edits to either profile stay separate.

Uninstalling the old app can remove trust in the shared root. On Linux, each time protection starts, Resa checks the certificate against the system and browser certificate stores. If a store no longer trusts the root, Resa passes HTTPS through for the affected clients and shows a warning in Overview and `resa status`. The browser then checks the site's own certificate. HTTP rules still apply.

Sometimes Resa can't tell whether a browser trusts the root, for example when `certutil` is missing or the browser keeps its certificates somewhere unusual. HTTPS from that browser then passes through too, and Resa says so the first time it happens. You won't hear about browsers you don't use.

If only the browser stores trust the root, the status names the browsers where HTTPS filtering is active. Chromium uses `~/.pki/nssdb` when that directory exists, otherwise `$XDG_DATA_HOME/pki/nssdb` (normally `~/.local/share/pki/nssdb`). Firefox uses its profile databases.

To replace a removed root, turn protection off, choose **Settings > Local certificate > Uninstall CA**, then turn protection on. Resa generates a new key and a **Resa Personal CA**. Your filter lists and rules stay in place.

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

Resa respects `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and `XDG_CACHE_HOME`. The runtime directory must be private and absolute.

On Windows everything is in `%LOCALAPPDATA%\Resa`, with the settings in its `Config` folder. On macOS the settings are in `~/Library/Application Support/Resa/Config` and the downloaded lists in `~/Library/Caches/Resa/filters`. The window and the core talk over a connection only your account can open.

## Removing Resa

Choose **Quit Resa** first. Closing the window can leave the tray running. Then, before you remove the program:

```sh
resa cleanup
```

It puts your proxy settings back, removes the certificate and turns off startup at login. Your lists and rules stay.

After that:

- **Linux package:** remove `resa` and `resa-desktop` with the package manager you installed them with.
- **Windows:** uninstall Resa in **Settings > Apps**. The setup program and Scoop run the cleanup for you. For the ZIP, open `Remove Resa.exe` and delete the folder when it says so.
- **macOS:** `brew uninstall resa`. Homebrew can't run the cleanup for you, so don't skip it.

A default `make install` on Linux writes these files:

```text
~/.local/bin/resa
~/.local/bin/resa-core
~/.local/bin/resa-desktop
~/.local/share/applications/resa.desktop
~/.local/share/icons/hicolor/scalable/apps/resa.svg
```

Remove those files to uninstall it. Keep the profile if you want your personal rules back after reinstalling.
