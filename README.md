<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/resa/word-dark.svg">
    <img src="assets/resa/word-light.svg" width="156" height="48" alt="Resa">
  </picture>
</h1>

<div align="center">

Resa stands for **Resa eats stinky ads**.

Install on [Linux](#linux), [Windows](#windows) or [macOS](#macos) · [Terminal](docs/terminal.md) · [User guide](docs/usage.md) · [Writing rules](docs/external/how-to-rules.md) · [Tiếng Việt](docs/usage.vi-VN.md)

![Turn protection on, inspect the rule that blocked player.js and let the next request through](docs/resa-demo.gif)

</div>

You may have noticed that Resa eats stinky ads begins with Resa, and you may be wondering what that one stands for. It stands for Resa eats stinky ads. So the proper full name is Resa eats stinky ads eats stinky ads, and the first word of that is, well, you see where this is going. I'd write the whole thing out for you, but GitHub has a file size limit.

Resa blocks ads and trackers from outside the browser. It runs on your own computer as a proxy, so it covers every app that uses the system proxy, including the ones that have no extensions to install.

## Who broke the page?

I like ad blockers until one of them breaks a page. The text loads, and where the video should be there's an empty rectangle. I turn the blocker off, the video comes back, and that tells me it was the blocker, but I still don't know which of a hundred thousand rules did it or which list it came from. The usual way out is to leave the blocker off for that page and forget about it, and then the ads are back.

So in Resa every blocked request is a row you can click. It shows which app sent the request, which filter list caught it, and the exact rule that matched.

In the recording up there, the player is blank because Resa blocked `player.js` with **403**. I was about to blame EasyList. Then I clicked the red row and saw **My rules**. I pressed **Allow domain**, and the next request reached my test server with **200**. ([Still image](docs/overview.png).) An exception like that applies on every site. If you only want it on one, [here's how to narrow it down](docs/external/how-to-rules.md#same-player-two-sites).

## In a terminal

![Resa in Konsole. A script gets blocked, then the exception in resa.conf lets the player load.](docs/terminal.gif)

Everything works from a terminal too. `Space` switches protection on and off. `B` lists the blocks, and `Enter` on one of them shows the rule. `E` opens [resa.conf](docs/terminal.md#edit-resaconf), because sometimes it's faster to just write the line yourself. `Q` closes the view and protection stays on.

## What a filter list can do

Most rules block a request. Some ads arrive together with the page itself, so there are also rules that change the page, the address, or the JSON an app asked for:

| Rule | What Resa does |
| --- | --- |
| `\|\|ads.example.org^` | Blocks the request |
| `$removeparam=utm_source` | Removes the parameter from the URL |
| `\|\|media.example.org^$script,header=x-source:ad` | Blocks delivery of scripts when the response contains `X-Source: ad` |
| `\|\|ads.example.org^$badfilter` | Disables the matching `\|\|ads.example.org^` network rule |
| `\|\|api.example.org^$jsonprune=$..adSlots` | Deletes the key from a JSON response |
| `example.org##.banner` | Hides the element |
| `example.org#?#.card:has-text(Sponsored)` | Hides the element by the text inside it |
| `example.org#%#//scriptlet('set-constant', 'adsEnabled', 'false')` | Runs the scriptlet before the page's own scripts |
| `example.org#%#window.ads = null` | Runs the JavaScript. Trusted lists and your own rules only |
| `example.org#$#.wall { display: none !important }` | Adds the CSS. Trusted lists and your own rules only |
| `@@\|\|example.org^$elemhide` | Leaves elements alone on that site. `$jsinject` does the same for scripts |

## Install

None of these packages are published yet. For now you have to [build Resa from source](docs/build.md).

### Linux

Resa is in [sweethome](https://github.com/clover1417/sweethome), my package repository. Add that once and your package manager takes care of the updates:

```sh
curl -fsSL https://raw.githubusercontent.com/clover1417/sweethome/main/setup.sh | sudo bash
```

| System | Install |
| --- | --- |
| Debian, Ubuntu, Mint | `sudo apt install resa-desktop` |
| Fedora | `sudo dnf install resa-desktop` |
| openSUSE | `sudo zypper install resa-desktop` |
| Arch, CachyOS | `sudo pacman -Syu resa-desktop` |

Then launch **Resa** from your application menu, or run `resa gui`. If you only want the terminal version, install `resa` instead. It does the same things, both of them talk to the same Rust process.

If you'd rather build it yourself, [it's one command](docs/build.md#build-it-on-linux) once the tools are there.

On Hyprland, and on any other desktop that doesn't set the proxy for you, turn protection on and use [`resa run`](docs/terminal.md#launch-an-app-through-resa) to launch a compatible app through Resa.

### Windows

Run the setup program from the [latest release](https://github.com/clover1417/resa/releases/latest). There's one for x64 and one for ARM64. It installs for your user only, so it doesn't need an administrator. To update, run the new one over the old one.

If you use [Scoop](https://scoop.sh), updates come along with everything else:

```powershell
scoop bucket add sweethome https://github.com/clover1417/sweethome
scoop install sweethome/resa
```

Windows may warn you that it doesn't know the publisher, because I don't pay for a signing certificate. Choose **More info > Run anyway**. The release page has checksums if you want to compare the file first.

### macOS

You need macOS 13 or later, and it works on both Apple silicon and Intel.

```sh
brew tap clover1417/sweethome https://github.com/clover1417/sweethome
brew install resa
resa gui
```

macOS asks for your password when Resa changes the proxy settings or installs its certificate.

## Check that it works

**Turn on protection** starts a proxy on your computer. Most of the web is HTTPS now, and to filter that, Resa has to read the requests locally and then open a separate TLS connection to the site. That's why the first run may ask to install a local root certificate. That's a big thing to say yes to, so read [what gets installed and how to remove it](docs/build.md#removing-resa) first.

To see it work, open **Rules** with `Ctrl+4` and add:

```text
||example.org^$document
```

Open [example.org](https://example.org/?resa-check) and look for **Blocked by Resa**. If it's there, everything works. Delete the line and reload to get the page back. Changes save by themselves.

**Blank embed?** Open **Activity** with `Ctrl+2`, clear **Blocked only** and reload the page. For a CodePen on web.dev, search for `codepen.io`. Click a blocked row and you'll see the rule. If it says **Allowed**, the request went through, and the next place to look is [the connection and the element hiding rules](docs/usage.md#the-player-is-still-blank).

Tiếng Việt: [Hướng dẫn sử dụng](docs/usage.vi-VN.md) · [Terminal và tệp cấu hình](docs/terminal.vi-VN.md) · [Cú pháp quy tắc](docs/external/how-to-rules.vi-VN.md)

## What gets past it

- Resa only sees traffic that's sent through its proxy. Some apps ignore the proxy settings of the desktop and the environment, and Resa never sees those.
- HTTPS filtering needs the local root certificate. You can [remove it](docs/build.md#removing-resa) whenever you like.
- HTTPS to an IP address, apps that pin their certificate and sites with a broken certificate all pass through unfiltered.
- Rules using `$redirect`, `$replace` or `$csp` are skipped.
- I work on Linux. The Windows and Mac versions are tested on GitHub's machines, which are a lot cleaner than a computer somebody has used for three years. [Tell me](https://github.com/clover1417/resa/issues) when something is off.

## Filtering 100,000 requests

![CPU time, latency and memory for the four builds on the same 12 lists](docs/matcher.svg)

I ran four builds through the same requests with the same 12 lists. All four agreed on every block and every redirect, which was the part I was nervous about. Since then the Rust core also keeps the order and encoding of the query parameters it doesn't touch when it removes tracking data. The [measurements](docs/performance.md) come with instructions for running them yourself, and you should, because everybody's own benchmark looks good.

## The code

| Folder | What's in it |
| --- | --- |
| [core/](core) | Rust: the proxy, the filter engine and the `resa` terminal app |
| [matcher/](matcher) | Rust: the URL index the engine matches requests against |
| [ui/](ui) | The desktop app, in Qt 6 QML and C++ |
| [internal/](internal), [cmd/](cmd) | Go: the proxy settings, certificate and sign-in code for Windows and macOS, and the core inherited from Zen Desktop, kept to check the Rust one against |
| [jslibs/](jslibs) | TypeScript: the scriptlets and extended CSS that run inside filtered pages. The UI doesn't use it |

To change something, start with [CONTRIBUTING.md](CONTRIBUTING.md). The [development guide](docs/development.md) follows one request from the desktop proxy to the rule you see in Activity, and covers the tests, screenshots and memory measurements.

Thanks to Zen Desktop for the inspiration.

[MIT license](LICENSE) · [Third-party notices](COPYING.md)
