# Where the time went

[Build Rei](build.md#linux-installation) · [Raw measurements](bench-results.json) · [Replay script](../scripts/bench-matcher)

I wanted to know how much faster Rust would be. The first useful answer came from a Go profile. Rei was checking 1,783 rules against every URL in this set. Most of them wanted to remove a query parameter. Checking for a tracking parameter on a URL that doesn't have it turns out to be a pretty expensive hobby.

![CPU time, p95 latency and resident memory for the original Go, indexed Go and Rust-backed matchers](matcher.svg)

I kept the optimized Go build in the comparison. Otherwise Rust would get credit for the work that Go had already saved.

## What changed?

**Original Go** is [eee3966](https://github.com/clover1417/rei/commit/eee396644cc171b5f1c747a767ebd2b253a57db4), with the same measurement code as the other builds.

**Indexed Go** looks up [removal rules](../internal/networkrules/params.go) by decoded parameter name. For some anchored regular expressions it can narrow the search by the first character. Large domain lists use suffix lookups. Both changes carry over to the Rust build.

**Rust + Go** moves the compiled [URL patterns](../matcher/src/lib.rs) and [literal rules](../matcher/src/literals.rs) into Rust. For a wildcard pattern, Rust picks a relatively rare four-byte sequence that has to occur in a match. It checks the full pattern only when that sequence turns up. Go still parses the lists, handles regular expressions, short or ambiguous patterns and live edits, resolves exceptions and applies actions. The proxy and Qt app are the same in both builds.

## Results

Each cell is the median of three runs on a Core i7-12700H running Linux. The matcher processed 100,000 requests per run. All nine runs produced identical block decisions and redirect URLs: **35,978 blocked, 7,500 redirected, 56,522 passed through**.

| Build | Mean | p50 | p95 | p99 | CPU time |
|:--|--:|--:|--:|--:|--:|
| Original Go | 131.88 µs | 119.71 µs | 197.94 µs | 245.43 µs | 13.634 s |
| Indexed Go | 53.13 µs | 47.49 µs | 95.51 µs | 118.41 µs | 5.672 s |
| Rust + Go | 41.25 µs | 37.89 µs | 67.55 µs | 83.98 µs | 4.526 s |

Switching from indexed Go to Rust cut CPU time by **20.2%** and p95 latency by **29.3%**. For the Rust build, 95 out of every 100 requests finished filtering in about 68 microseconds or less.

| Build | Load time | RSS after load | RSS at end | Peak RSS |
|:--|--:|--:|--:|--:|
| Original Go | 1.455 s | 155.3 MiB | 285.5 MiB | 313.6 MiB |
| Indexed Go | 1.460 s | 155.9 MiB | 286.7 MiB | 297.5 MiB |
| Rust + Go | 1.349 s | 156.9 MiB | 288.0 MiB | 291.2 MiB |

Rust used about 1 MiB more than indexed Go after loading. Its peak varied from 289 to 328 MiB across runs. I wouldn't pick a build on the strength of that peak column.

## Run it on your machine

Use Linux, Go, a C compiler, Rust with Cargo, Python 3 and a checkout with the baseline commit. Start protection once to populate the filter cache. From the repository root:

```sh
cache="${XDG_CACHE_HOME:-$HOME/.cache}/rei/filters"
scripts/bench-matcher "$cache" --rounds 3 --output /tmp/rei-results.json
```

I pinned this run to logical CPUs 4 through 7 with `taskset -c 4,5,6,7` before the command. The script sets `GOMAXPROCS=4`, copies the cache once, rotates the build order and launches a fresh process for each run. My snapshot had 12 files totaling 54,534,247 bytes. The [JSON](bench-results.json) includes the snapshot hash, input and output hashes, compiler versions and each run. Updated lists will give you a different workload.

The [generator](../internal/networkrules/differential_test.go) mixes names from the lists with fixed test rules, subdomains, lookalikes, paths, query strings and navigation requests. It sends nothing over the network. The script rejects different input hashes or any byte difference in the recorded decisions and redirect targets.

**Latency** times `ModifyReq` only. **CPU** counts user and system time during replay, including request construction, hashing and writing results. **Load time** includes parsing, sample collection and index construction. **RSS** covers the whole test process, including the samples. The first reading follows a forced garbage collection; peak includes loading. Browser, Qt, TLS, DNS and page rendering are outside this test.
