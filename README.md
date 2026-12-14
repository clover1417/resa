# Zen Qt

Zen Qt is a Linux fork of [Zen](https://github.com/irbis-sh/zen-desktop) for KDE Plasma 6. It runs the Go filtering proxy in `zen-core` and the Kirigami desktop application in `zen-qt`. With a system tray, closing the window keeps protection running until you choose Quit from the tray. Without a tray, closing the window stops both processes.

## Build and test

Build with Go 1.27, a C++20 compiler, CMake, Ninja, Qt 6 and KDE Frameworks 6. The [fork guide](docs/qt-fork.md) lists the dependencies, installation paths, tests and measurements. See the [feature table](docs/qt-parity.md) for the desktop controls.

```sh
make
make test
make ui-shots
```

The executables are in `build/bin`. Tests use temporary profiles, loopback fixtures and stub desktop and certificate commands. Screenshots are written to `build/shots`.

The desktop app shares the existing Zen profile and local CA. Starting protection can install a root certificate and configure system proxy settings. The Qt fork has no self-updater. Use the local Makefile for installation; upstream release archives contain a different application.

## Special Thanks

Zen exists thanks to the support of many incredible people and organizations, including:

- Our contributors
  <a href="https://github.com/irbis-sh/zen-desktop/graphs/contributors">
  <img src="https://opencollective.com/irbis-sh/contributors.svg?width=890&button=false" alt="Avatars of all GitHub contributors to Zen" />
  </a>

- Our sponsors
  <a href="https://opencollective.com/irbis-sh#backers" target="_blank" rel="noreferrer noopener">
  <img src="https://opencollective.com/irbis-sh/backers.svg?width=890&button=false" alt="Avatars of all backers of Zen on Open Collective" />
  </a>

- [SignPath](https://signpath.io) and [SignPath Foundation](https://signpath.org/), who generously provide a free Windows certificate and code signing

  <a href="https://signpath.io" target="_blank" rel="noreferrer noopener">
  <img src="./assets/signpath-logo.png" width="260" />
  </a>

## License

This project is licensed under the [MIT License](https://github.com/irbis-sh/zen-desktop/blob/master/LICENSE). Some code and assets included with Zen are licensed under different terms. For more information, see the [COPYING](https://github.com/irbis-sh/zen-desktop/blob/master/COPYING.md) file.
