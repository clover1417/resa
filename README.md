<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/resa/word-dark.svg">
    <img src="assets/resa/word-light.svg" width="156" height="48" alt="resa">
  </picture>
</h1>

<div align="center">

resa stands for **resa eats stinky ads**.

Install on [linux](#linux), [windows](#windows) or [macOS](#macos) · [Terminal](docs/terminal.md) · [User guide](docs/usage.md) · [Writing rules](docs/external/how-to-rules.md) · [Tiếng Việt](docs/usage.vi-VN.md)

![Turn protection on, inspect the rule that blocked player.js and let the next request through](docs/block-demo.gif)

</div>

You may have noticed that resa eats stinky ads begins with resa. So what does that one stand for? resa eats stinky ads. Which makes the proper full name resa eats stinky ads eats stinky ads, where the first word is, well, you see where this is going. I'd write the whole thing out for you, but github has a file size limit.

Anyway, it blocks ads and trackers from outside the browser, as a proxy running on your own computer. That way it covers every app that uses the system proxy, even the ones that never had extensions.

## Who broke the page?

I like ad blockers, right until one of them breaks a page. The text loads fine, but where the video should be there's just an empty rectangle. So you turn the blocker off and the video is back, which means it was the blocker, but then which rule was it? There are a hundred thousand of them. Usually I'd give up at that point and leave the blocker off for that page, and now the ads are back too.

That's why in resa every blocked request is a row you can click, and then it tells you who sent it and which rule killed it.

Take the blank player in the recording. resa blocked `player.js` with **403**, and I was about to blame easylist for it, until I clicked the red row and it said **My rules**, so that one was on me. Then I pressed **Allow domain**, and the next request reached my test server with **200** ([still image](docs/overview.png)). That exception works on every site, so if you only want it on one, [here's how to narrow it down](docs/external/how-to-rules.md#same-player-two-sites).

## In a terminal

![resa in konsole. A script gets blocked, then the exception in resa.conf lets the player load.](docs/terminal.gif)

If you'd rather stay in a terminal, everything works from there too:

- `Space` switches protection on and off
- `B` lists the blocks, `Enter` on one of them shows the rule
- `E` opens [resa.conf](docs/terminal.md#edit-resaconf), because sometimes it's faster to just write the line yourself
- `Q` closes the view (protection stays on)

## What a filter list can do

Most rules just block a request. But some ads arrive together with the page itself, so there's nothing left to block, and for those there are rules that change the page, the address, or the JSON an app asked for:

| Rule | What resa does |
| --- | --- |
| `\|\|ads.example.org^` | Blocks the request |
| `$removeparam=utm_source` | Removes the parameter from the URL |
| `\|\|media.example.org^$script,header=x-source:ad` | Blocks delivery of scripts when the response contains `X-Source: ad` |
| `\|\|ads.example.org^$badfilter` | Disables the matching `\|\|ads.example.org^` network rule |
| `\|\|api.example.org^$jsonprune=$..adSlots` | Deletes the key from a JSON response |
| `example.org##.banner` | Hides the element |
| `example.org#?#.card:has-text(Sponsored)` | Hides the element by the text inside it |
| `example.org#%#//scriptlet('set-constant', 'adsEnabled', 'false')` | Runs the scriptlet before the page's own scripts |
| `example.org#%#window.ads = null` | Runs the javascript. Trusted lists and your own rules only |
| `example.org#$#.wall { display: none !important }` | Adds the CSS. Trusted lists and your own rules only |
| `@@\|\|example.org^$elemhide` | Leaves elements alone on that site. `$jsinject` does the same for scripts |

## Install

### linux

resa is in [sweethome](https://github.com/clover1417/sweethome), which is where I keep the packages for all my apps. This one line adds it and installs resa, and your package manager takes care of the updates from then on. It's the same for debian, ubuntu, mint, fedora, opensuse, arch and cachyos:

```sh
curl -fsSL https://raw.githubusercontent.com/clover1417/sweethome/main/setup.sh | sudo bash -s resa-desktop
```

Then open **Resa** from your application menu, or run `resa gui`. If you only want the terminal version, install `resa` instead. You're not missing out on anything, since both talk to the same rust process.

The window needs debian 13, ubuntu 24.04, mint 22 or something newer. debian 12 is too old for it, so over there `resa` is the one to install.

If you'd rather build it yourself, it's [one command](docs/build.md#build-it-on-linux) once the tools are there.

On hyprland, or any other desktop that doesn't set the proxy for you, there's one more step. Turn protection on first, then use [`resa run`](docs/terminal.md#launch-an-app-through-resa) to launch a compatible app through resa.

### windows

Get the setup program from the [latest release](https://github.com/clover1417/resa/releases/latest), x64 or arm64, and run it. It only installs for your user, so it doesn't need an administrator. When there's a new version, just run that one over the old one.

If you use [scoop](https://scoop.sh), the updates come along with everything else:

```powershell
scoop bucket add sweethome https://github.com/clover1417/sweethome; scoop install sweethome/resa
```

windows may warn you that it doesn't know the publisher. That's because I don't pay for a signing certificate, so choose **More info > Run anyway**. The release page has checksums in case you want to compare the file first.

### macOS

You need macOS 13 or later, and both apple silicon and intel work.

```sh
brew tap clover1417/sweethome https://github.com/clover1417/sweethome && brew install resa
resa gui
```

macOS asks for your password the first time, because resa has to install its certificate. After that you can turn it on and off as often as you like without typing it again, unless your account isn't an admin.

## Check that it works

**Turn on protection** starts a proxy on your computer. Most of the web is HTTPS these days, so in order to filter it, resa has to read the requests locally and then open its own TLS connection to the site. This is also why the first run may ask to install a local root certificate. That's a big thing to say yes to, so please read [what gets installed and how to remove it](docs/build.md#removing-resa) first.

To see it work, open **Rules** with `Ctrl+4` and add:

```text
||example.org^$document
```

Then open [example.org](https://example.org/?resa-check) and look for **Blocked by Resa**. If it's there, everything works, so you can delete the line again and reload to get the page back. Changes save by themselves.

**Blank embed?** Open **Activity** with `Ctrl+2`, clear **Blocked only** and reload the page. Then search for the site the embed comes from (for a codepen on web.dev that's `codepen.io`) and click a blocked row to see the rule. If it says **Allowed**, the request went through, so the problem is somewhere else, most likely in [the connection or the element hiding rules](docs/usage.md#the-player-is-still-blank).

Tiếng Việt: [Hướng dẫn sử dụng](docs/usage.vi-VN.md) · [Terminal và tệp cấu hình](docs/terminal.vi-VN.md) · [Cú pháp quy tắc](docs/external/how-to-rules.vi-VN.md)

## What gets past it

- resa only sees traffic that's sent through its proxy, and some apps just ignore your proxy settings. There's nothing I can do about those.
- HTTPS filtering needs the local root certificate. You can [remove it](docs/build.md#removing-resa) whenever you like.
- HTTPS to an IP address, apps that pin their certificate and sites with a broken certificate all pass through unfiltered.
- Rules using `$redirect`, `$replace` or `$csp` are skipped.
- I work on linux, so the windows and mac versions are tested on github's machines, which are a lot cleaner than a computer somebody has used for three years. [Tell me](https://github.com/clover1417/resa/issues) when something is off.

## Filtering 100,000 requests

![CPU time, latency and memory for the four builds on the same 12 lists](docs/matcher.svg)

I sent the same requests through four builds with the same 12 lists, and I was honestly a bit nervous about whether they'd agree. They did, on every single block. Of course everybody's own benchmark looks good, so you can [run it yourself](docs/performance.md). One thing has changed since then, the rust core now leaves the rest of a URL alone when it removes tracking stuff.

## The code

| Folder | What's in it |
| --- | --- |
| [core/](core) | rust: the proxy, the filter engine and the `resa` terminal app |
| [matcher/](matcher) | rust: the URL index the engine matches requests against |
| [ui/](ui) | The desktop app, in qt 6 QML and C++ |
| [internal/](internal), [cmd/](cmd) | Go: the proxy settings, certificate and sign-in code for windows and macOS, and the core inherited from zen desktop, kept to check the rust one against |
| [jslibs/](jslibs) | TypeScript: the scriptlets and extended CSS that run inside filtered pages. The UI doesn't use it |

If you want to change something, start with [CONTRIBUTING.md](CONTRIBUTING.md). After that, the [development guide](docs/development.md) follows one request all the way from the desktop proxy to the rule you see in Activity.

Thanks to zen desktop for the inspiration.

[MIT license](LICENSE) · [Third-party notices](COPYING.md)
