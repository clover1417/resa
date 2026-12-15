<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/rei/word-dark.svg">
    <img src="assets/rei/word-light.svg" width="130" height="56" alt="Rei">
  </picture>
</h1>

Rei blocks stinky ads and trackers in apps that use the system proxy. You can click a blocked request to see which app sent it, which filter list caught it, and the exact rule that matched.

Rei stands for **Rei Eats Interstitials**. I'd expand the R, but GitHub has a file size limit.

[Install on Linux](#linux) · [Install on Windows](#windows-x64) · [User guide](docs/usage.md) · [Writing rules](docs/external/how-to-rules.md) · [Tiếng Việt](docs/usage.vi-VN.md)

![Turn protection on, inspect the rule that blocked player.js and let the next request through](docs/rei-demo.gif)

*I was about to blame EasyList. Then I clicked the red row and saw **My rules**.* [Still image](docs/overview.png)

Rei blocked `player.js` with **403**. I clicked **Allow domain** and the next request reached my test server: **200**. That exception applies everywhere. [Watch me narrow it to one site](docs/external/how-to-rules.md#same-player-two-sites).

## Install

### Linux

You'll need Go 1.27.3 or newer, a C++20 compiler, Make, CMake 3.24+, Ninja and Qt 6.8+. The [build guide](docs/build.md#linux-dependencies) has the Qt modules and an Arch Linux install command.

```sh
git clone https://github.com/clover1417/rei.git
cd rei
make install
"$HOME/.local/bin/rei"
```

`make install` builds both executables and adds **Rei** to your application menu. It installs under `~/.local`, so run it as your normal user.

For the Rust matcher, install Rust and Cargo and use `make ENGINE=rust install` instead. The [build guide](docs/build.md#linux-installation) covers both builds.

### Windows x64

If you have a packaged build, extract the whole folder and run **rei.exe**. Keep `rei-core.exe`, the DLLs and the plugin folders beside it.

Building from this repository? Open a Qt 6 x64 developer prompt with [the build tools](docs/build.md#windows-toolchain) on `PATH`. GitHub's **Download ZIP** contains source code.

```bat
git clone https://github.com/clover1417/rei.git
cd rei
scripts\build-windows.cmd
build\windows\app\rei.exe
```

## Check that it works

**Turn on protection** starts a proxy on your computer. To filter HTTPS, Rei reads requests locally and opens a separate TLS connection to the site. The first run may ask to install a local root certificate. [What gets installed and how to remove it](docs/build.md#removing-rei)

Open **Rules** with `Ctrl+4` and add:

```text
||example.org^$document
```

Open [example.org](https://example.org/?rei-check). Look for **Blocked by Rei**. Delete the line and reload. Changes save automatically.

**Blank embed?** Open **Activity** with `Ctrl+2`, clear **Blocked only** and reload. For a CodePen on web.dev, search for `codepen.io`. Click a blocked row to see the rule. If it says **Allowed**, [check the connection and element hiding rules](docs/usage.md#the-player-is-still-blank).

Tiếng Việt: [Hướng dẫn sử dụng](docs/usage.vi-VN.md) · [Cú pháp quy tắc](docs/external/how-to-rules.vi-VN.md)

## Go or Rust?

![100,000 requests on an i7-12700H: original Go 197.9 µs p95, indexed Go 95.5 µs, Rust with Go 67.6 µs](docs/matcher.svg)

Most of the speedup came from indexing rules in Go. Moving the compiled URL matcher to Rust saved another **20% CPU time**. Both builds still use the Go proxy. [Results, memory use and how to rerun the benchmark](docs/performance.md)

## Working on Rei

The [development guide](docs/development.md) follows a request from the desktop proxy to the rule you see in Activity. It also covers isolated tests, screenshots and memory measurements.

Thanks to Zen Desktop for the inspiration.

[MIT license](LICENSE) · [Third-party notices](COPYING.md)
