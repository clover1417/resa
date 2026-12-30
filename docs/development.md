# Working on resa

[Build and install](build.md) · [Code conventions](reference/code-conventions.md) · [Filter syntax](external/how-to-rules.md)

## Follow a request

Start with the request in the [demo](../README.md): a client asks the running proxy for `/player.js` on a local HTTP server. In Rules, I added `||localhost/player.js$script`. The first request gets a 403. After **Allow domain**, the same request reaches the server and gets a 200.

[platform.rs](../core/src/platform.rs) publishes the PAC script and remembers the previous proxy settings. [proxy.rs](../core/src/proxy.rs) accepts the connection and finds the [client process](../core/src/proxy/owner.rs). HTTPS arrives as a CONNECT, which [tunnel.rs](../core/src/proxy/tunnel.rs) either decrypts or relays untouched.

Each request then goes through `run` in [exchange.rs](../core/src/proxy/exchange.rs). It asks the [rule engine](../core/src/engine.rs) for a decision. Follow `decide` into the [URL index](../matcher/src/lib.rs) for literal and wildcard matches. An allowed request goes upstream through the [DNS and TLS client](../core/src/dns.rs).

## Follow a page

Add `example.org#%#//scriptlet('set-constant', 'adsEnabled', 'false')` and load example.org. [page.rs](../core/src/page.rs) decided what this rule means when the list was compiled. When the request comes in, `Engine::additions` collects the scripts and styles for that hostname, minus anything an exception turns off.

[rewrite.rs](../core/src/proxy/rewrite.rs) decompresses the response and reads it until the first `<script>`. [html.rs](../core/src/page/html.rs) inserts the additions there and [csp.rs](../core/src/page/csp.rs) lets them past the page's Content Security Policy. The rest of the page streams through. `$jsonprune` takes the same route with [jsonprune.rs](../core/src/jsonprune.rs) in place of the HTML code.

Everything under `page/` and `jsonprune.rs` takes bytes or strings and returns bytes or strings, so their tests need no proxy and no network.

A small testing trap: the proxy returns **403** for a blocked script and can return **200** with a local block page for a navigation. Check the body before congratulating your test server.

[The core](../core/src/app.rs) keeps separate buffers for the latest 200 requests and 200 actions. The [terminal](../core/src/bin/resa.rs) and [qt bridge](../ui/bridge.cpp) share a [private connection](../core/src/main.rs): a unix socket on linux and macOS, a [named pipe](../core/src/system/windows.rs) on windows.

## Where the systems differ

Filtering is the same rust code everywhere. What differs sits behind [platform.rs](../core/src/platform.rs): proxy settings, certificate trust, who opened a connection, startup at sign-in and system DNS. On linux that's [rust](../core/src/platform/linux.rs). On windows and macOS the core starts [resa-platform](../cmd/resa-platform/main.go), a small go program, and asks it over a pipe nobody else can reach. Go already had that part right, so I kept it.

There are three copies of it, one for the proxy, one for the certificate and one for the quick questions, like which program opened a connection. It used to be a single one, and then macOS asked for a password and everything else had to stand in line behind that window until somebody came back from lunch.

If the core or the proxy copy dies, the old proxy settings still come back. If you break that, people lose their internet, so test it first.

## Run the tests on linux

Install the [build dependencies](build.md#linux-dependencies), bash, python 3, openssl and `dbus-run-session`. The process tests use linux procfs. From the repository root:

```sh
make test
```

This builds the app, runs both rust test suites, exercises the proxy against local servers, checks linux profile migration and drives the qt interface. [scripts/isolated](../scripts/isolated) creates a temporary home and runtime directory, supplies desktop and trust-store stubs, and uses qt's offscreen renderer. Use it for individual tests too. Your browser has enough going on already.

```sh
scripts/isolated python3 tests/terminal.py
scripts/isolated python3 tests/e2e.py
scripts/isolated python3 tests/regressions.py
```

`regressions.py` takes test names as arguments, for example `scripts/isolated python3 tests/regressions.py jsonprune_removes_matching_keys`.

If a local root is already installed in the system anchor directory, the harness uses `unshare` and a private mount to keep the ownership checks inside the test home. This requires util-linux and access to unprivileged user namespaces.

The python suite runs the binaries in `build/bin`. Run `make` after changing the source if you're invoking the suite directly.

Trying two versions side by side? Give each its own folder, for example `make test BUILD_DIR=build/before`.

## Why does the second start take less time?

When you pause protection, [the core](../core/src/app.rs) holds the compiled filter for up to five minutes. It can reuse that work if the rules and list selection haven't changed and there are no temporary exceptions to clear. A restart of the entire process is a cold start. Keep those cases separate when timing the switch.

## Change the interface or help text

The window lives in [Main.qml](../ui/Main.qml). Follow [Navigation.qml](../ui/Navigation.qml) to the five pages. The skyline combines [QML](../ui/Panorama.qml) with [C++ drawing code](../ui/skyline.cpp). Translations live in [ui/locales](../ui/locales).

The desktop help viewer loads the English and Vietnamese usage and rule guides from qt resources. Keep those four files readable offline. The reader turns inline GIFs into links to the corresponding recordings on github. Rebuild the UI after editing them.

```sh
make ui-shots
```

Open `build/shots` to compare the two window sizes, both themes and both languages. The [UI test fixture](../ui/test.cpp) supplies sample requests so screenshots don't contain anyone's browser history.

## Record the demo again

```sh
make demo
```

This starts resa with a throwaway home folder and a small local server and saves four recordings in `build/demo`. `block-demo` blocks `player.js` and allows it again. `exception-demo` narrows that exception to one site. Each comes in English and Vietnamese. `overview.png` is a still from the first one. It needs ffmpeg and a linux that lets normal users create namespaces, which is how the recording gets a clean computer of its own. Watch them before you copy them to `docs/`. If the window changed, so should the picture people see first.

## Check the scripts that run inside pages

```sh
scripts/check-js
```

It needs node 24.15 or a newer 24 release. The script checks and tests [jslibs/](../jslibs), builds both bundles and compares them with the ones inside resa. If they differ, someone changed one without the other.

## Build the packages

`make packages` puts a deb, an rpm, an arch package and an archive in `build/packages`. They only run on systems as new as yours, so don't hand them out. The ones people install are built on github.

## Check a matcher change

`make test` exercises the rust core. To check the go code, install go 1.27.3+ and run `scripts/isolated go test ./...`.

To compare every decision with the original go core on 100,000 requests, run:

```sh
CARGO_TARGET_DIR=build/native python3 tests/compare.py
```

One difference is allowed: rust keeps the remaining query parameters in their original order and go sorts them. Anything else fails, here and in every pull request.

For [CPU time, latency and memory](performance.md), run:

```sh
scripts/bench-matcher "${XDG_CACHE_HOME:-$HOME/.cache}/resa/filters"
```

To measure the core while changing subscriptions:

```sh
scripts/measure-rss build/bin/resa-core
```

With no cache path the script generates synthetic rules. To measure a particular set of subscriptions, pass a filter cache directory. The test uses copies of the lists and toggles an extra local list eight times.

```sh
cache="${XDG_CACHE_HOME:-$HOME/.cache}/resa/filters"
scripts/measure-rss build/bin/resa-core "$cache"
scripts/compare-matcher "$cache"
```

The comparison runs 100,000 generated requests through the indexed go matcher and the one in commit `3dc48f3`. It needs that commit in the local git history and an existing filter cache. It reports the number of different decisions and exits with a nonzero status if any differ.

## Artwork and fonts

The [terminal renderer](../core/src/bin/resa/art.rs) reads the desktop SVG and renders it through the kitty graphics protocol in konsole. Terminals without inline images get the same artwork in colored cells. If you edit [skyline.cpp](../ui/skyline.cpp), regenerate the two terminal layers from the repository root:

```sh
g++ -fPIC -std=c++20 -Iui scripts/terminal-art.cpp ui/skyline.cpp $(pkg-config --cflags --libs Qt6Quick) -o build/terminal-art
build/terminal-art
```

The UI uses [Geist](../ui/fonts/OFL-Geist.txt), [JetBrains Mono](../ui/fonts/JetBrainsMono-OFL.txt), [Departure Mono](../ui/fonts/DepartureMono-LICENSE.txt), [Departure Mono Viet](../ui/fonts/OFL-DepartureMonoViet.txt) from [vietfont](https://github.com/tinhtute/vietfont/tree/f941213b02911b54c521253e15c5cc4afca35168/fonts/departure-mono-viet) and icons adapted from [Lucide](https://lucide.dev/license). See [COPYING.md](../COPYING.md) for third-party notices.
