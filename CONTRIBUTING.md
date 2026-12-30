# Contributing to Resa

An ad got through? A page broke? That is already a contribution. Open an issue with the address, the rule from **Activity** if there is one, and whether pausing protection fixes it. Remove anything private from the address first.

Want to change the code? Here is the short path on Linux:

```sh
git clone https://github.com/clover1417/resa.git
cd resa
make test
```

That needs the [build dependencies](docs/build.md#linux-dependencies). It builds everything, starts the proxy against servers on your own computer and clicks through the window without showing it. The tests get a temporary home folder and pretend certificate stores, so your browser, proxy settings and certificates are left alone. For a change in the terminal app or proxy only, `make core` builds just those.

The [development guide](docs/development.md) follows one request from the browser to the red row in Activity. Read that before the code. The [code conventions](docs/reference/code-conventions.md) are short.

## What am I changing?

| Path | Language | Used on |
| --- | --- | --- |
| [core/](core), [matcher/](matcher) | Rust | Linux, Windows and macOS |
| [cmd/resa-platform/](cmd/resa-platform) and what it uses in [internal/](internal) | Go | Windows and macOS |
| The rest of [internal/](internal) | Go | Nowhere. It's the original core, kept to compare decisions with |
| [ui/](ui) | Qt 6, C++ | Linux, Windows and macOS |

New filtering features go in the Rust core. No Windows or Mac at hand? Open the pull request anyway. GitHub builds both, installs them and checks that an ad really gets blocked.

## Before you send a change

- Run `make test`. For the Go code, run `scripts/isolated go test ./...` as well. For anything in [jslibs/](jslibs), run `scripts/check-js`.
- A filtering change comes with a test that fails without it.
- If the window changed, run `make ui-shots` and add the pictures to the pull request. They use sample requests, so nobody sees your browsing history.
- New text in the window goes in both [English](ui/locales/en-US.json) and [Vietnamese](ui/locales/vi-VN.json). If you only speak one, say so and leave the other to me.

## Privacy rules

People let Resa read their encrypted traffic, so these don't change:

- When HTTPS can't be filtered safely, it passes through untouched. Never weaken a certificate check to block one more ad.
- Requests stay on the computer. No statistics, no reports, no remote logging.
- A list can only add its own scripts and styles after the person using Resa trusts it. A file can never grant that to itself.
- Turning protection off puts the old proxy settings back, and the certificate can always be removed from **Settings**.
