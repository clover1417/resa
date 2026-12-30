#!/bin/bash
set -euo pipefail
export HOMEBREW_NO_AUTO_UPDATE=1
tap=resa/local
brew tap-new "$tap" --no-git
formulas="$(brew --repository "$tap")/Formula"
mkdir -p "$formulas"
cp packages/resa.rb "$formulas/"
if brew command trust >/dev/null 2>&1; then brew trust --formula "$tap/resa"; fi
cache=$(brew --cache "$tap/resa")
mkdir -p "$(dirname "$cache")"
cp packages/*-macos-"$(uname -m | sed s/arm64/aarch64/)".tar.gz "$cache"
brew install --formula "$tap/resa"
brew test "$tap/resa"
app="$(brew --prefix resa)/libexec/Resa.app"
codesign --verify --strict --deep "$app"
test -s "$(brew --prefix resa)/share/doc/resa/THIRD-PARTY.txt"
python3 tests/hosted-proxy.py "$app/Contents/MacOS"
brew uninstall "$tap/resa"
test ! -e "$app"
brew untap "$tap"
