<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/resa/word-dark.svg">
    <img src="assets/resa/word-light.svg" width="156" height="48" alt="Resa">
  </picture>
</h1>

Resa blocks stinky ads and trackers in apps that use the system proxy. You can click a blocked request to see which app sent it, which filter list caught it, and the exact rule that matched.

Resa stands for **Resa eats stinky ads**. I'd expand the R, but GitHub has a file size limit.

[Install on Linux](#linux) · [Install on Windows](#windows-x64) · [Terminal](docs/terminal.md) · [User guide](docs/usage.md) · [Writing rules](docs/external/how-to-rules.md) · [Tiếng Việt](docs/usage.vi-VN.md)

![Turn protection on, inspect the rule that blocked player.js and let the next request through](docs/resa-demo.gif)

*I was about to blame EasyList. Then I clicked the red row and saw **My rules**.* [Still image](docs/overview.png)

Resa blocked `player.js` with **403**. I clicked **Allow domain** and the next request reached my test server: **200**. That exception applies everywhere. [Watch me narrow it to one site](docs/external/how-to-rules.md#same-player-two-sites).

## In a terminal

![Resa in Konsole. A script gets blocked, then the exception in resa.conf lets the player load.](docs/terminal.gif)

`Space` switches protection. Press `B` to see blocks, select a request and press `Enter` for the rule. `E` opens [resa.conf](docs/terminal.md#edit-resaconf). `Q` closes the view and leaves protection alone.

## What a filter list can do

| Rule | What Resa does |
| --- | --- |
| `\|\|ads.example.org^` | Blocks the request |
| `$removeparam=utm_source` | Removes the parameter from the URL |
| `\|\|api.example.org^$jsonprune=$..adSlots` | Deletes the key from a JSON response |
| `example.org##.banner` | Hides the element |
| `example.org#?#.card:has-text(Sponsored)` | Hides the element by the text inside it |
| `example.org#%#//scriptlet('set-constant', 'adsEnabled', 'false')` | Runs the scriptlet before the page's own scripts |
| `example.org#%#window.ads = null` | Runs the JavaScript. Trusted lists and your own rules only |
| `example.org#$#.wall { display: none !important }` | Adds the CSS. Trusted lists and your own rules only |
| `@@\|\|example.org^$elemhide` | Leaves elements alone on that site. `$jsinject` does the same for scripts |

## Install

### Linux

For the terminal and proxy, install stable Rust with Cargo, a C toolchain, CMake and Make. [Linux packages](docs/build.md#linux-dependencies)

```sh
git clone https://github.com/clover1417/resa.git
cd resa
make install-cli
"$HOME/.local/bin/resa"
```

Want the window too? Install the [Qt dependencies](docs/build.md#linux-dependencies) and run `make install`. Launch **Resa** from your application menu or run `resa gui`. Both interfaces talk to the same Rust process.

### Windows x64

If you have a packaged build, extract the whole folder and run **resa.exe**. Keep `resa-core.exe`, the DLLs and the plugin folders beside it.

Building from this repository? Open a Qt 6 x64 developer prompt with [the build tools](docs/build.md#windows-toolchain) on `PATH`. GitHub's **Download ZIP** contains source code.

```bat
git clone https://github.com/clover1417/resa.git
cd resa
scripts\build-windows.cmd
build\windows\app\resa.exe
```

## Check that it works

**Turn on protection** starts a proxy on your computer. To filter HTTPS, Resa reads requests locally and opens a separate TLS connection to the site. The first run may ask to install a local root certificate. [What gets installed and how to remove it](docs/build.md#removing-resa)

Open **Rules** with `Ctrl+4` and add:

```text
||example.org^$document
```

Open [example.org](https://example.org/?resa-check). Look for **Blocked by Resa**. Delete the line and reload. Changes save automatically.

**Blank embed?** Open **Activity** with `Ctrl+2`, clear **Blocked only** and reload. For a CodePen on web.dev, search for `codepen.io`. Click a blocked row to see the rule. If it says **Allowed**, [check the connection and element hiding rules](docs/usage.md#the-player-is-still-blank).

Tiếng Việt: [Hướng dẫn sử dụng](docs/usage.vi-VN.md) · [Terminal và tệp cấu hình](docs/terminal.vi-VN.md) · [Cú pháp quy tắc](docs/external/how-to-rules.vi-VN.md)

## What it can't do

- Resa only sees apps that use the system proxy.
- HTTPS filtering needs the local root certificate. You can [remove it](docs/build.md#removing-resa).
- HTTPS to an IP address, apps that pin their certificate and sites with a broken certificate pass through unfiltered.
- Rules using `$redirect`, `$replace`, `$csp` or `$badfilter` are skipped.
- These features are in the Rust core on Linux. Windows still runs the older Go core.

## Filtering 100,000 requests

![CPU time, latency and memory for the four builds on the same 12 lists](docs/matcher.svg)

All four builds agreed on every block and redirect. Rust used **more** memory right after loading the lists and **less** by the last request. [Measurements and replay instructions](docs/performance.md)

## Working on Resa

| Folder | What's in it |
| --- | --- |
| [core/](core) | Rust: the proxy, the filter engine and the `resa` terminal app |
| [matcher/](matcher) | Rust: the URL index the engine matches requests against |
| [ui/](ui) | The desktop app, in Qt 6 QML and C++ |
| [internal/](internal), [cmd/](cmd) | Go: the core inherited from Zen Desktop, still used on Windows |
| [jslibs/](jslibs) | TypeScript: the scriptlets and extended CSS that run inside filtered pages. The UI doesn't use it |

The [development guide](docs/development.md) follows a request from the desktop proxy to the rule you see in Activity. It also covers isolated tests, screenshots and memory measurements.

Thanks to Zen Desktop for the inspiration.

[MIT license](LICENSE) · [Third-party notices](COPYING.md)
