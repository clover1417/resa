# Changelog

## 0.1.0

- Block ads and trackers in every app that uses the system proxy.
- Click a blocked request to see the app that sent it, the list that caught it and the exact rule. Allow it with one more click.
- A window, a terminal view and plain commands. All three control the same resa.
- Works with easylist and adguard lists. It understands [part of their syntax](docs/external/how-to-rules.md): blocking, hiding elements, cleaning tracking parameters out of links and running scriptlets.
- Encrypted DNS, and a choice of which apps get filtered.
- Never decrypts the banks, password managers and sign-in pages on [its list](internal/sysproxy/exclusions/common.txt). You can add your own.
- An imported list can't run its own scripts until you trust it.
- English and Vietnamese.
- Linux, windows and macOS, with the same filtering on all three.
- `resa cleanup` puts everything back before you uninstall.

Turning protection off puts your old proxy settings back.
