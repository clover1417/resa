# Working on Rei

[Build and install](build.md) · [Code conventions](reference/code-conventions.md) · [Filter syntax](external/how-to-rules.md)

## Follow a request

Start with the request in the [demo](../README.md): a Python client asks the running proxy for `/player.js` on a local HTTP server. In Rules, I added `||localhost/player.js$script`. The first request gets a 403. After **Allow domain**, the same request reaches the server and gets a 200.

The desktop reads a [PAC script](../internal/sysproxy/pac.go) from Rei. It can send a host directly to the network or point the app at Rei's loopback port. [App routing](../internal/routing/policy.go) picks which processes get filtered. A connection can reach the proxy and still pass through unchanged.

For filtered HTTPS, [the CONNECT handler](../internal/proxy/proxy.go) accepts the browser's TLS connection with a locally issued certificate. It hands the request to [the filter](../internal/filter/filter.go). The [network matcher](../internal/networkrules/networkrules.go) checks exceptions and applies the matching rules. In this example, the filter can answer the browser locally without asking the server for `player.js`.

One detail worth knowing before you write a test: Rei returns **403** for a blocked resource such as this script. For a top-level browser navigation it can return **200** with a [local block page](../internal/networkrules/response.go) explaining the decision. If you only check for a 200, your test might be celebrating a very successful block.

For an allowed request, the proxy makes its own upstream connection. If the first TLS read produces no bytes for 1.5 seconds, [the TLS dialer](../internal/proxy/handshake.go) tries another connection with the ClientHello header and body in separate records. The two attempts share a timeout. This happens before the HTTP request is sent. The retry keeps certificate verification enabled.

[Activity](../internal/app/live.go) starts a record when the request arrives. A block, modification or redirect updates that record with the matching rules. This is why **Allowed** can appear even when the upstream connection fails. To debug a blank frame, check the connection error as well as the filter decision.

The [Qt bridge](../ui/bridge.cpp) talks to [rei-core](../cmd/rei-core/rpc.go) over a local socket on Linux or a named pipe on Windows. [Overview](../ui/Terminal.qml) asks for the latest 30 requests. [Activity](../ui/Activity.qml) searches a larger snapshot. The core keeps the latest 200 requests and the latest 200 filter actions in separate buffers, so a burst of allowed requests won't immediately bury a block.

## Run the tests on Linux

Install the [build dependencies](build.md#linux-dependencies), Bash, Python 3, OpenSSL and `dbus-run-session`. The process tests use Linux procfs. From the repository root:

```sh
make test
```

This builds the app, runs the Go tests, exercises the proxy against local servers, checks Linux profile migration and drives the Qt interface. [scripts/isolated](../scripts/isolated) creates a temporary home and runtime directory, supplies desktop and trust-store stubs, and uses Qt's offscreen renderer. Use it for individual tests too. Your browser has enough going on already.

```sh
scripts/isolated go test -count=1 ./internal/filter ./internal/proxy
scripts/isolated go test -race ./...
scripts/isolated python3 tests/e2e.py
```

The Python suite runs the binaries in `build/bin`. Run `make` after changing the source if you're invoking the suite directly.

## Why does the second start take less time?

When you pause protection, [the core](../internal/app/app.go) holds the compiled filter for up to five minutes. It can reuse that work if the rules haven't changed, the lists are fresh and there are no temporary exceptions to clear. A restart of the entire process is a cold start. Keep those cases separate when timing the switch.

## Change the interface or help text

The window lives in [Main.qml](../ui/Main.qml). Follow [Navigation.qml](../ui/Navigation.qml) to the five pages. The skyline combines [QML](../ui/Panorama.qml) with [C++ drawing code](../ui/skyline.cpp). Translations live in [ui/locales](../ui/locales).

The desktop help viewer loads the English and Vietnamese usage and rule guides from Qt resources. Keep those four files readable offline. The reader turns inline GIFs into links to the corresponding recordings on GitHub. Rebuild the UI after editing them.

```sh
make ui-shots
```

Open `build/shots` to compare the two window sizes, both themes and both languages. The [UI test fixture](../ui/test.cpp) supplies sample requests so screenshots don't contain anyone's browser history.

## Check a matcher change

Run `make ENGINE=rust test` to build the Rust static library, run its unit tests and exercise the Go core, proxy and desktop with that library linked. The default `make test` uses Go throughout the matcher.

For [CPU time, latency and memory](performance.md), run:

```sh
scripts/bench-matcher "${XDG_CACHE_HOME:-$HOME/.cache}/rei/filters"
```

To measure the core while changing subscriptions:

```sh
scripts/measure-rss build/bin/rei-core
```

With no cache path the script generates synthetic rules. To measure a particular set of subscriptions, pass a filter cache directory. The test uses copies of the lists and toggles an extra local list eight times.

```sh
cache="${XDG_CACHE_HOME:-$HOME/.cache}/rei/filters"
scripts/measure-rss build/bin/rei-core "$cache"
scripts/compare-matcher "$cache"
```

The comparison runs 100,000 generated requests through the current matcher and the one in commit `3dc48f3`. It needs that commit in the local Git history and an existing filter cache. It reports the number of different decisions and exits with a nonzero status if any differ.

## Artwork and fonts

The UI uses [Geist](../ui/fonts/OFL-Geist.txt), [JetBrains Mono](../ui/fonts/JetBrainsMono-OFL.txt), [Departure Mono](../ui/fonts/DepartureMono-LICENSE.txt), [Departure Mono Viet](../ui/fonts/OFL-DepartureMonoViet.txt) from [vietfont](https://github.com/tinhtute/vietfont/tree/f941213b02911b54c521253e15c5cc4afca35168/fonts/departure-mono-viet) and icons adapted from [Lucide](https://lucide.dev/license). See [COPYING.md](../COPYING.md) for third-party notices.
