#!/usr/bin/env sh
set -eu
src=$(dirname "$0")
if [ "$#" -ne 0 ] || [ ! -f "$src/ui/zen-qt.desktop.in" ]; then
    echo 'Run ./install.sh from the Zen Qt checkout without arguments. See docs/qt-fork.md.' >&2
    exit 1
fi
exec make -C "$src" install
