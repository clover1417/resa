<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/rei/word-dark.svg">
    <img src="assets/rei/word-light.svg" width="130" height="56" alt="Rei">
  </picture>
</h1>

Rei blocks ads and trackers in Linux and Windows apps that use the system proxy. Click a blocked request to see which app sent it, which filter list caught it, and the exact rule that matched.

[Install on Linux](#linux) · [Install on Windows](#windows-x64) · [User guide](docs/usage.md) · [Writing rules](docs/external/how-to-rules.md) · [Tiếng Việt](docs/usage.vi-VN.md)

![Rei opens the Blocked counter, inspects the rule for banner.js, then switches protection off and back on.](docs/rei-demo.gif)

*Sample traffic. Here, `banner.js` matched **My rules**. Good thing I checked before filing a bug against EasyList.* [Still image](docs/overview.png)

## Install

### Linux

You'll need Go 1.27.3 or newer, a C++20 compiler, Make, CMake 3.24+, Ninja and Qt 6.8+. The [build guide](docs/build.md#linux-dependencies) has the Qt modules and an Arch Linux install command.

```sh
git clone --branch qt-ui https://github.com/clover1417/zen-qt.git rei
cd rei
make install
"$HOME/.local/bin/rei"
```

`make install` builds both executables and adds **Rei** to your application menu. It installs under `~/.local`, so run it as your normal user.

### Windows x64

If you have a packaged build, extract the whole folder and run **rei.exe**. Keep `rei-core.exe`, the DLLs and the plugin folders beside it.

Building from this repository? Open a Qt 6 x64 developer prompt with [the build tools](docs/build.md#windows-toolchain) on `PATH`. GitHub's **Download ZIP** contains source code.

```bat
git clone --branch qt-ui https://github.com/clover1417/zen-qt.git rei
cd rei
scripts\build-windows.cmd
build\windows\app\rei.exe
```

## Check that it works

**Turn on protection** starts a proxy on your computer. To filter HTTPS, Rei reads requests locally and opens a separate TLS connection to the site. The first run may ask to install a local root certificate. [What gets installed and how to remove it](docs/build.md#removing-rei)

Here's a quick test that doesn't depend on finding a website with an ad on it. Open **Rules** with `Ctrl+4` and add this line:

```text
||example.org^$document
```

Open [example.org](https://example.org/?rei-check) in your browser. You should see **Blocked by Rei**. Click the **Blocked** counter in Rei, then the `example.org` row. Under **Rule / My rules** you'll find the line you just added.

Delete the line and reload the page. Rules save automatically. The `$document` part matters: it tells Rei to block a page you deliberately opened.

## Why is the embed blank?

Open **Activity** (`Ctrl+2`), clear **Blocked only** and reload the page. Search for the host serving the embed. A lesson on `web.dev`, for example, loads its demos from `codepen.io`.

**Blocked** gives you a rule to investigate. **Allowed** means the request passed the filter. A connection can still time out, and adding an exception won’t fix a timeout. [Troubleshoot a missing embed or an empty log](docs/usage.md)

Tiếng Việt: [Hướng dẫn sử dụng](docs/usage.vi-VN.md) · [Cú pháp quy tắc](docs/external/how-to-rules.vi-VN.md)

## Working on Rei

The [development guide](docs/development.md) follows a request from the desktop proxy to the rule you see in Activity. It also covers isolated tests, screenshots and memory measurements.

Rei is a fork of [Zen Desktop](https://github.com/irbis-sh/zen-desktop). The GitHub repository still uses the name `zen-qt`. The installed programs are `rei` and `rei-core`.

[MIT license](LICENSE) · [Third-party notices](COPYING.md)
