# What does a filter cost?

[Measurements](bench-results.json) · [Replay script](../scripts/bench-matcher) · [Build resa](build.md#build-it-on-linux)

I was ready to blame go. Then the profiler showed me 1,783 rules that ran on every URL. Most wanted to remove query parameters. We were looking for tracking parameters on URLs without a question mark.

![Four implementations filtering the same 100,000 requests](matcher.svg)

I kept the indexed go version in the test. Otherwise rust would get credit for the work I finally stopped doing.

## Original measurements: one set of requests, four builds

[Original go](https://github.com/clover1417/resa/commit/eee396644cc171b5f1c747a767ebd2b253a57db4) runs the same measurement harness as [indexed go](../internal/networkrules/params.go). The latter looks up rules by decoded parameter name. The hybrid adds a [rust URL index](../matcher/src/lib.rs) but still hands matches back to go. The linux build runs the [whole decision](../core/src/engine.rs) in rust, including regular expressions, exceptions and query cleanup.

Each build saw **35,978 blocks, 7,500 redirects and 56,522 passes**. The harness compared every recorded decision and redirect URL byte for byte across all 16 runs. These measurements predate support for `$badfilter` and changes to query cleanup in the linux core.

| Build | Mean | p50 | p95 | p99 | CPU time |
|:--|--:|--:|--:|--:|--:|
| Original go | 199.59 µs | 185.92 µs | 320.29 µs | 418.57 µs | 20.509 s |
| Indexed go | 82.29 µs | 72.72 µs | 154.77 µs | 207.47 µs | 8.768 s |
| rust + go | 68.60 µs | 62.41 µs | 121.77 µs | 154.83 µs | 7.380 s |
| rust | 42.69 µs | 37.19 µs | 86.09 µs | 110.68 µs | 4.412 s |

Against indexed go, the rust engine used **49.7% less CPU time**. Against the hybrid, the savings were **40.2%**. In the rust run, 95% of requests finished filtering in about 86 microseconds or less.

| Build | Load time | RSS after load | RSS at end | Peak RSS |
|:--|--:|--:|--:|--:|
| Original go | 2.537 s | 91.5 MiB | 158.8 MiB | 308.1 MiB |
| Indexed go | 2.420 s | 91.9 MiB | 158.2 MiB | 313.7 MiB |
| rust + go | 2.298 s | 92.8 MiB | 159.9 MiB | 315.6 MiB |
| rust | 1.971 s | 117.2 MiB | 117.3 MiB | 124.3 MiB |

The rust process started **24.4 MiB above** the hybrid after loading. It ended **42.6 MiB below** it. I kept both readings because picking just one makes for two very different headlines.

## Replay with the current engines

Use a linux checkout with the baseline commit, go 1.27.5+, rust with cargo, a C compiler, cmake, make and python 3. Start protection once to fill the cache.

```sh
cache="${XDG_CACHE_HOME:-$HOME/.cache}/resa/filters"
scripts/bench-matcher "$cache" --rounds 4 --output /tmp/resa-results.json
```

I pinned the command to logical CPUs 4 through 7 on a Core i7-12700H with `taskset -c 4-7`. The script sets `GOMAXPROCS=4`, copies the filters once, rotates the order and starts a fresh process for every run. The tables show the median of each metric across four runs. Other work on this laptop included building and recording the UI. See the [individual runs](bench-results.json) for the spread.

The replay checks that all four builds see the same input. It fails if the three go-based builds disagree or if a build changes its output across runs. It compares rust and go byte for byte, with one reported difference allowed: rust can preserve the original order of the remaining query fields while go sorts them by key. For example, removing `track` from `?track=a&ref=b&ok=1` leaves `?ref=b&ok=1` on linux and `?ok=1&ref=b` in go. Any other difference fails the replay.

The snapshot contained 12 files totaling 54,534,247 bytes. The [generator](../internal/networkrules/differential_test.go) writes a single stream of 100,000 requests using names from the lists, lookalikes, subdomains, navigations, paths and query strings. Updated lists change the workload. The replay stays offline.

**Latency** measures `ModifyReq` in go and request classification plus `decide` in rust. **CPU time** includes reading the stream, building requests, hashing and writing decisions. **Load time** is separate. **RSS** covers each test process; peak includes loading. These figures leave out the desktop, DNS, TLS, network waits, page rendering and response body filters.
