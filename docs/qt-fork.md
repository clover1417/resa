# Zen Qt for Linux

## Build and run

The tested environment was Go 1.27.5, CMake 4.5.1, Ninja 1.13.2, Qt 6.12.1 and Kirigami 6.32.0. The build needs Make, a C++20 compiler, Qt Quick, Quick Controls, Widgets, Network and Test, and KDE Frameworks Kirigami, IconThemes and ColorScheme. At runtime the QML imports also need Qt Quick Dialogs, Layouts, the KDE desktop controls style and a theme with icons. Tests use Bash, Python 3 and Linux procfs.

- `make` builds the production binaries `build/bin/zen-core` and `build/bin/zen-qt`, plus the test driver `build/bin/zen-ui-test`. The version comes from `git describe` or the Make variable `VERSION`.
- `make test` runs the Go suite, the integration tests and the desktop test. `make ui-shots` saves PNGs in `build/shots/`. Each target runs the test processes through `scripts/isolated`.
- The install target is `make install`. Its default prefix is `~/.local`. It places the two programs together in `bin/`, the launcher in `share/applications/zen-qt.desktop` and the SVG in `share/icons/hicolor/scalable/apps/zen-qt.svg`. Installation was excluded from verification.
- The desktop entry launches `zen-qt`. It starts its sibling core if needed. `--hidden` leaves the window uncreated when there is a system tray; `--start` requests protection as soon as the control socket connects. Both flags can be combined. A second launch signals the first window, forwarding `--start` if supplied. The core can also run independently with `--start`.
- Space toggles protection when the page has focus. Ctrl+Space works from the window. Ctrl+1 through Ctrl+5 select pages. Close releases the QML engine. With no tray, Close also stops protection and exits both processes. Quit from the tray and Ctrl+Q always stop both processes.

Starting protection outside the isolated test harness changes system proxy settings and may ask to install a certificate. The old Zen and this fork share the XDG profile. The core checks for a live Zen PAC before installing a CA and again before changing desktop proxy settings.

## Ownership and data flow

`cmd/zen-core` is a Go daemon. It owns configuration migrations, filter downloads and cache, the intercepting proxy, PAC, local CA, DNS, process routing, autostart entry and request history. `ui/` is a Qt Widgets application with a `QSystemTrayIcon` and a Qt Quick window. Kirigami provides icons, headings, search, status messages, separators and placeholders. The window switches from a sidebar to bottom navigation at narrow widths. The settings palette comes from KDE or an explicit light or dark scheme.

The core keeps the existing profile layout, including the Linux XDG overrides:

| Default location | Contents |
| --- | --- |
| `~/.config/zen/config.json` | Existing schema, including lists, custom rules, locale, DNS, routing, ports and CA state. The optional `theme` field defaults to the system scheme. Updates use a temporary file and rename. |
| `~/.local/share/zen/certs/` | Existing `rootCA.pem` and key. The upstream disk certificate store is reused. |
| `~/.local/share/zen/logs/` | Rotating logs. |
| `~/.cache/zen/filters/` | Filter list cache. |
| `~/.config/autostart/Zen-autostart.desktop` | The autostart switch checks the executable and both launch flags. An upstream launcher appears as off for Zen Qt and remains untouched until you enable Qt autostart, which atomically replaces it with the sibling `zen-qt --start --hidden` command. |

The core locks a file in the runtime directory before removing a stale socket. Control uses newline-delimited JSON-RPC 2.0 at `$XDG_RUNTIME_DIR/zen-qt.sock`, created with mode 0600. Each line is one request, response or notification. Requests use named parameters. For example:

```json
{"jsonrpc":"2.0","id":1,"method":"GetConfig","params":{"languages":["vi-VN","en-US"]}}
{"jsonrpc":"2.0","id":2,"method":"Status"}
{"jsonrpc":"2.0","id":3,"method":"SetRules","params":{"value":["||ads.example.org^"]}}
{"jsonrpc":"2.0","method":"changed","params":{"topic":"activity"}}
```

The last example is a server notification. Each client has a bounded queue of invalidations per topic (`activity`, `config`, `status`). Clients fetch snapshots after connecting or reconnecting. Qt refreshes the activity view at most once per 120 ms during sustained traffic and releases its copy on exit from Activity. Slow socket writers run outside the request path. A separate local activation socket, `zen-qt-ui.sock`, only forwards desktop launch intents. HTTP listeners are for proxy, PAC and filtering services.

List and rule edits are serialized and saved immediately by the core. The rules editor batches typing for 250 ms and flushes on close. After 300 ms without a new edit, the core builds a replacement filter, network rule set and asset handler. Further edits cancel a superseded live download. The old filter continues serving while the replacement builds. A single atomic pointer publishes the generation. Request context keeps response processing and CNAME matching on the same generation. Session allow rules are replayed during publication. The listener, PAC URL and existing client connections survive. The inherited fetch policy uses cached data on failure and logs lists unavailable from either source.

The core keeps two bounded rings of references: the last 200 requests and the last 200 requests it blocked, redirected or modified. Activity shows both together, up to 400 rows, newest request first, so neither kind hides the other. Each request owns its event, so a late response updates the original record even after its slot in the recent ring has been reused. Counts last for the core process lifetime, including window closes and protection toggles. Bypassed traffic, opaque tunnels and internal assets are outside the filter log.

## Defects and regression tests

Line numbers refer to the original revision `769b395`. Integration cases are in `tests/e2e.py`. The [parity table](qt-parity.md) maps the removed bindings to the Qt controls and the checks performed.

| Original site | Cause and change | Verification |
| --- | --- | --- |
| `frontend/src/FilterLists/index.tsx:147,224`, `frontend/src/Rules/index.tsx:59`, `internal/app/app.go:243` | The UI disabled edits while running and the proxy owned one filter built at startup. Live generation replacement handles list and rule edits, including bursts of toggles. | `TestFilterGenerationPinnedPerRequest`, `TestRunBuildPasses`, integration `exercise`: three rapid toggles produce one rebuild; a stalled list fetch can be removed while the same connection still serves requests. |
| `internal/app/app.go:170`, `internal/sysproxy/manager.go:76,111` | Cleanup depended on the UI closing. The core now handles SIGINT, SIGTERM and SIGHUP, including during startup. On the next launch it recognizes Zen's loopback PAC path and numeric cache token, and clears an active entry only on connection refusal. A listening peer prevents startup. Stop checks the saved URL before clearing it. | `exercise`: graceful signals, SIGKILL followed by recovery, live peer refusal, a replacement PAC left intact, cancellation during download. |
| `internal/networkrules/rulemodifiers/removejsconstant/removejsconstant.go:104,114` | The HTML rewriter parsed every script body as JavaScript. An inline JSON-LD object reproduced the unexpected colon error. Non-executable data scripts and scripts with a source URL are now left intact; executable scripts and modules still pass through the rewriter. | `TestInlineDataIsNotJavaScript` checks output and logs. This reproduction uses a local fixture, with no live YouTube capture. |
| `internal/process/net_linux.go:205`, `internal/proxy/proxy.go:211`, `internal/sysproxy/manager.go:174` | A client can close its socket after netlink returns the inode and before the proxy scans `/proc/*/fd`. Resolution runs once per connection. The code silences `ErrNotFound` and uses unknown-owner routing. Other errors are still logged. | `TestOwnerClosesBetweenNetlinkAndProcScan` finds the test PID with the client open, closes only the client, then gets `ErrNotFound` for the same inode. `TestMissingOwnerCachedWithoutNoise` checks caching and logging. This reproduces one cause. The original log cannot distinguish it from an inaccessible descriptor, and the missing PID remains unknown. |
| `internal/app/filter.go:92` | Finalizing the tree released references but left temporary heap pages resident. The core requests garbage collection and scavenging after publication and on stop. | `scripts/measure-rss`, below. |
| `frontend/src/RequestLog/index.tsx:43,47` | History lived in a mounted React component. The core now owns the bounded history and counters. | `TestRecentActivityBounded` checks wraparound and late responses. Integration `tray` opens a window after 205 requests and checks IDs 205 through 6. |
| `internal/app/app.go:156` | A fixed one-second wait tried to avoid missing startup events. Launch now uses socket readiness and initial snapshots. Start reserves the transition before another command can cancel it. | Desktop test starts on connection. Integration `desktop` verifies `--hidden --start` without a tray, second launch and reconnect. `exercise` pipelines Start and Stop. |
| `internal/proxy/clienthello.go:90,106,187` | The first classical key share could be incompatible with the hybrid share. The mirror now omits incompatible eager shares, keeps advertised groups and fills the empty classical slot from the generated hybrid X25519 key. | Original `TestMirroredHelloMatchesClient` and `TestProxyMirrorsClientHello` pass without assertion changes. `TestHybridHelloRetriesP384` checks classical retry without fallback. |
| `internal/networkrules/rulemodifiers/removejsconstant/ast.go:132` | An object spread has no property name. Reading its literal panicked. The walker now skips unnamed entries. | `TestPruneBesideSpread` |
| `internal/config/config.go:279,401` | Getters exposed mutable slice storage after unlocking. A toggle could change a snapshot already being read. The config clones list and rule slices. | `TestFilterListSnapshotSurvivesToggle` |
| `internal/config/config.go:420` | The proxy port setter persisted negative ports and values above 65535. Both port setters now enforce the same range. | `TestInvalidProxyPortRejected`, integration with automatic and fixed port pairs |
| `internal/sysproxy/pac.go:22` | A quote in an ignored host broke the generated JavaScript. The host array is now serialized as JSON. | `TestIgnoredHostsQuoted` and a loopback PAC fetch in `exercise` |
| `internal/proxy/proxy.go:192` | HTTP shutdown left hijacked clients connected. The proxy cancels the lifetime of hijacked CONNECT and WebSocket connections on stop. | `TestStopClosesConnect` previously timed out waiting for EOF. |

### Follow-up regressions

These locations refer to the first Qt implementation, before the review fixes.

| Site | Change | Regression check |
| --- | --- | --- |
| `internal/app/live.go:94,106` | An allow used to overwrite a previous action. The separate action ring stores each acted-on request once. | `TestAllowedTrafficDoesNotEvictActions` keeps all three actions after 600 allows. `TestActionHistoryWrapsOncePerRequest` retains 200 of 201 actions. `exercise` checks a 403 followed by 206 successful requests. |
| `internal/sysproxy/ownership_linux.go:70,98` | On KDE, reading or clearing secondary GSettings can fail without blocking startup or shutdown. The core logs a warning. | `kde_without_gnome_schema` covers missing schema, reset failure, primary GNOME failure and a live PAC in the secondary settings. |
| `internal/autostart/autostart_linux.go:31,50` | File existence previously counted as enabled. Read the main desktop entry, check the target and flags, and replace an obsolete entry on enable. | `TestEnableReplacesUpstreamLauncher`, `TestAutostartChecksDesktopEntry`, `TestMigrationV0250MovesLinuxAutostartEntry` and the RPC check in `exercise`. |
| `ui/desktop.cpp:7,47` | Closing without a tray previously left an unreachable process. Close checks tray availability and sends Quit when necessary. | `testNoTrayClose` uses the offscreen platform without a tray. `testRunningCore` simulates an available tray and checks that closing keeps protection on. |
| `ui/bridge.cpp:38,39` | Detached launches hid early exit status and repeated indefinitely. Qt monitors the child, displays its startup error even on hidden launch, and waits for Reconnect. After a successful connection it still reconnects automatically on core restart. | `testStartupFailure` uses a malformed `config.json`, checks one startup attempt in 3.2 seconds, repairs the profile, clicks Reconnect and closes the recovered core. `desktop` checks automatic restart. |
| `internal/networkrules/parse.go`, `internal/ruletree/ruletree.go` | Grouping allocations by filter generation reduces retained and peak memory during live replacement. | `TestRuleIdentityAcrossBlocks`, `TestMultipleRulesForOneDomain`, `TestDomainBucketMatchesTree`, `TestDomainBucketInsertAfterCompact` and the million-rule measurement below. |

### TLS reproduction

On this machine Go 1.27.5 selects X25519MLKEM768 and a P-384 fallback by default (`crypto/tls/handshake_client.go:207`). In uTLS 1.8.2, `handshake_client_tls13.go:601` attempts key agreement with the classical key before using the hybrid key at line 613. The hybrid peer's 32 X25519 bytes cannot be decoded as a P-384 public key. Removing the incompatible share alone also fails because line 63 requires a classical key slot. The fix supplies that slot using the generated X25519 component when needed. Servers can still request P-384 via HelloRetryRequest.

With the original proxy files overlaid, the two tests saw 3 and 5 ClientHellos instead of 2 and 3, with `tls: invalid server key share` in the logs. The fixed dialer passes both comparisons. The same source-overlay check reproduced the old failures for the inline data, object spread, port validation, mutable snapshot, PAC quoting and CONNECT shutdown tests.

## Memory measurement

`scripts/measure-rss` builds a stripped production core and runs `tests/e2e.py memory` in isolation. To measure a saved build, pass its path as the sole argument. The baseline is the Qt core before the review fixes. Both versions already called `debug.FreeOSMemory()` after publication.

The harness serves 16 generated lists of 65,536 unique hosts over loopback. Approximately 60% are domain rules, 20% hosts-file entries and 20% image rules. It also serves the checked-in EasyList and EasyPrivacy fixtures and toggles a separate one-rule list eight times. The log must confirm 1,048,576 generated rules on every build, including startup. Each sample reads the same core process's `VmRSS` and cumulative `VmHWM` from `/proc/<pid>/status`. The final sample follows 150 seconds without edits.

The parser now groups rule objects, text, trie nodes and leaf values into blocks with the lifetime of a filter generation. This separates long-lived allocations from parsing scratch so more pages can be released together. The mutable domain index stores single values directly. Duplicate patterns can still match multiple rules through the trie. Activity copies the displayed rule text so a history entry cannot keep an entire text block alive.

| Stage | Before RSS, KiB | After RSS, KiB | Before peak, KiB | After peak, KiB |
| --- | ---: | ---: | ---: | ---: |
| Startup | 158,728 | 143,432 | 305,844 | 269,152 |
| First reload | 196,052 | 145,408 | 439,324 | 388,852 |
| Eighth reload | 253,600 | 147,636 | 439,324 | 394,536 |
| 150 seconds idle | 253,640 | 147,672 | 439,324 | 394,536 |

On this workload idle RSS fell from **247.7 to 144.2 MiB (41.8%)** and the peak fell from **429.0 to 385.3 MiB (10.2%)**. The test fails if idle RSS grows at least 25% above startup. The baseline grew 59.8%; the revised core grew 3.0%. The eight toggles took 1.65 to 1.71 seconds before and 1.52 to 1.58 seconds after, including the 300 ms debounce. During reload both generations must coexist until publication, and requests in flight can keep the old generation alive longer.

A second full run of the updated core measured 140,608 KiB at startup, 143,748 KiB after the first reload, 145,932 KiB after the eighth, and 145,996 KiB (142.6 MiB) after 150 seconds idle. Peak RSS was 389,576 KiB (380.4 MiB). The eight toggles took 1.48 to 1.55 seconds.

The tables above are synthetic measurements. A second measurement used a copy of an installed profile (11 lists, about 1.05 million rules) in an isolated home, with eight live reloads and 150 seconds idle:

| Stage | Before review fixes, MB | After, MB |
| --- | ---: | ---: |
| Startup | 232 | 219 |
| First reload | 349 | 256 |
| Eighth reload | 381 | 265 |
| 150 seconds idle | 379 | 265 |
| Peak | 494 | 486 |

On the same lists, the upstream and revised matchers made identical block and redirect decisions for 263,230 generated requests. No request in that sample exercised a rule that only modifies a request.

## Found in live testing

The installed app was driven on Plasma Wayland through accessibility, the tray menu over D-Bus and Chrome. These defects passed the earlier tests.

| Defect | Change | Test |
| --- | --- | --- |
| Every request kept its filter generation until it finished, so each download or socket left open across a list or rule change pinned about 170 MB (1.3 GB with six). | The request drops the filter after the response headers, or before a websocket tunnel starts. | `TestOpenRequestsDoNotKeepReplacedFilter`, `TestWebsocketReleasesFilterState` |
| Stop waited 10 seconds and failed while a plain HTTP download or event stream was open. | Requests get 2 seconds, then the server closes them. | `TestStopEndsOpenResponse` |
| After an engine crash the window restarted it with protection off. | Protection resumes, at most once a minute; a second loss is reported. | `testCoreLoss` |
| Destroying the bridge while connected called back into destroyed members and could segfault. QProcess would also have killed a running core before it cleared the proxy. | The destructor disconnects first and terminates the core gracefully. | `testCoreLoss` |

Checked on the installed copy: menu start, login start through the generated autostart unit, three logout cycles, tray stop, start and quit, list and rule changes from the window, autostart, language and theme, browsing and video playback. The screen was locked for part of the run, so the live window was not inspected visually. Reboot, suspend, network changes and native file dialogs were not tested.

## Verification boundaries

The harness creates a temporary HOME, XDG paths and private runtime directory, disables display and bus access, forces offscreen software rendering and puts desktop stubs first on PATH. The stubs record calls and simulate KDE and GSettings proxy state. Certificate helper commands including pkexec and certutil cannot reach the system store. The tests use a generated local CA, stubbed installation and loopback HTTP fixtures.

- The build, vet, Go tests, race-enabled Go suite, integration tests and offscreen desktop tests passed. CMake reported missing optional Vulkan headers during configuration. The clean compiler run produced no project warnings.
- The test driver renders Overview, Activity, Filters, Rules, Settings, welcome/preferences, regional selection and connection. It checks the PNG size, label geometry, clipping and Qt warning messages. Long lists and settings scroll vertically.
- The desktop file was rendered with a temporary prefix and passed `desktop-file-validate`. Installation, desktop database integration, login, Wayland focus, native system tray rendering, file pickers, clipboard integration and external link launches were not exercised on a real desktop.
- No installed profile, original CA, system proxy settings or trust database were used for testing. No live DNS provider, public filter download, live YouTube page or hardware-backed key was tested. Linux retains the upstream disk-backed key support.
- New Qt strings are translated into English and Vietnamese. The remaining ten inherited catalogues fall back to English for new keys. The upstream Nix package, release automation and non-Linux platform builds are outside the tested Makefile path and still contain legacy build references.

## Verification commands

Run from the repository root. The Makefile wraps its tests in `scripts/isolated`; the Go invocations below use that same isolation explicitly.

```sh
make
cmake --build build/ui --clean-first
scripts/isolated go vet ./...
scripts/isolated go test ./...
scripts/isolated go test -count=1 ./...
scripts/isolated go test -race -count=1 ./...
make test
make ui-shots
scripts/measure-rss
scripts/isolated go list -deps ./cmd/zen-core
ldd build/bin/zen-core build/bin/zen-qt
git diff --check
```

For the comparison, save the baseline executable from the previous Qt source before applying the changes, then run both binaries with the updated harness. Here `T` is a temporary directory.

```sh
# Previous Qt source
go build -tags prod -ldflags "-s -w -X github.com/irbis-sh/zen-desktop/internal/config.Version=measurement" -o "$T/previous" ./cmd/zen-core
# Updated source
scripts/measure-rss "$T/previous"
scripts/measure-rss
```

The first measurement exited with the RSS growth assertion after printing all samples. The updated core passed.

The Go suite passed in 34 packages, with eight additional packages containing no tests. The integration test reported seven passing groups. Both no-tray and invalid-config desktop checks passed. The desktop test passed all 32 page, locale and size combinations with no warnings. Both executables resolved their libraries. The core links libc and libresolv, with no GUI dependency. Neither executable links GTK or WebKit. The core dependency list contains no Wails or self-updater.

To validate the desktop entry without installing it, set `T` to a temporary directory, then run:

```sh
sed 's|@BINDIR@|/tmp/zen/bin|g' ui/zen-qt.desktop.in > "$T/zen-qt.desktop"
desktop-file-validate "$T/zen-qt.desktop"
test -s assets/logo.svg
```

The entry passed validation and the icon exists. The focused regression run also passed:

```bash
scripts/isolated go test -count=1 -run 'Test(MirroredHelloMatchesClient|ProxyMirrorsClientHello|HybridHelloRetriesP384|StopClosesConnect|IgnoredHostsQuoted|InvalidProxyPortRejected|FilterListSnapshotSurvivesToggle|InlineDataIsNotJavaScript|PruneBesideSpread|MissingOwnerCachedWithoutNoise|RecentActivityBounded|FilterGenerationPinnedPerRequest)$' ./internal/{proxy,config,sysproxy,networkrules/rulemodifiers/removejsconstant,process,app}
```
