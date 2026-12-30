#!/bin/bash
# Run in a disposable container with the package directory mounted read-only.
set -euo pipefail
[[ -f /.dockerenv && $UID == 0 && -d /packages ]] || exit 2
export HOME=/tmp/resa-package-test XDG_RUNTIME_DIR=/tmp/resa-runtime
export QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software LANG=C.UTF-8
mkdir -m700 "$HOME" "$XDG_RUNTIME_DIR"
cd /packages

start_cli() {
    local bin=$1
    for exe in resa resa-core; do
        [[ $("$bin/$exe" --version) == "Resa $VERSION" ]]
        if ldd "$bin/$exe" | grep -i qt; then exit 1; fi
    done
    "$bin/resa" lists >/dev/null
    [[ -S "$XDG_RUNTIME_DIR/resa.sock" ]]
    "$bin/resa" quit
    for _ in {1..50}; do
        [[ -S "$XDG_RUNTIME_DIR/resa.sock" ]] || return 0
        sleep .1
    done
    return 1
}

start_desktop() {
    local bin=$1
    [[ $("$bin/resa-desktop" --version) == "Resa $VERSION" ]]
    "$bin/resa" gui >"$HOME/ui.log" 2>&1 &
    local pid=$!
    for _ in {1..100}; do
        if [[ -S "$XDG_RUNTIME_DIR/resa.sock" && -S "$XDG_RUNTIME_DIR/resa-ui.sock" ]]; then break; fi
        sleep .1
    done
    sleep 1
    cat "$HOME/ui.log"
    kill -0 "$pid"
    [[ -S "$XDG_RUNTIME_DIR/resa.sock" && -S "$XDG_RUNTIME_DIR/resa-ui.sock" ]]
    "$bin/resa" gui
    kill "$pid"
    wait "$pid" || [[ $? == 143 ]]
    "$bin/resa" quit
    for _ in {1..50}; do
        [[ -S "$XDG_RUNTIME_DIR/resa.sock" ]] || return 0
        sleep .1
    done
    return 1
}

case "$1" in
    deb|cli)
        export DEBIAN_FRONTEND=noninteractive
        apt-get update
        install_packages() { apt-get install -y --no-install-recommends "$@"; }
        core=(./resa_*.deb)
        desktop=(./resa-desktop_*.deb)
        uninstall() { apt-get purge -y "$@"; }
        ;;
    fedora)
        install_packages() { dnf install -y "$@"; }
        core=(./resa-[0-9]*.rpm)
        desktop=(./resa-desktop-*.rpm)
        uninstall() { dnf remove -y "$@"; }
        ;;
    suse)
        install_packages() { zypper -n install --allow-unsigned-rpm "$@"; }
        core=(./resa-[0-9]*.rpm)
        desktop=(./resa-desktop-*.rpm)
        uninstall() { zypper -n remove "$@"; }
        ;;
    arch)
        # Containers often block pacman's download sandbox.
        sed -i '/^\[options\]/a DisableSandbox' /etc/pacman.conf
        pacman -Syu --noconfirm
        install_packages() { pacman -U --noconfirm "$@"; }
        core=(./resa-[0-9]*.pkg.tar.zst)
        desktop=(./resa-desktop-*.pkg.tar.zst)
        uninstall() { pacman -R --noconfirm "$@"; }
        ;;
    portable)
        apt-get update
        apt-get install -y --no-install-recommends xz-utils ca-certificates fonts-dejavu-core
        tar -C "$HOME" -xzf ./resa-*-linux-*.tar.gz
        test -s "$HOME/THIRD-PARTY.txt"
        start_cli "$HOME"
        start_desktop "$HOME"
        exit 0
        ;;
    *) exit 2 ;;
esac

install_packages "${core[@]}"
[[ ! -e /usr/bin/resa-desktop ]]
start_cli /usr/bin
if [[ $1 != cli ]]; then
    install_packages "${desktop[@]}"
    # Qt can't open a window on Wayland without this, and openSUSE has it in a separate package.
    [[ -n $(find /usr/lib* -path '*/wayland-shell-integration/libxdg-shell.so') ]]
    start_desktop /usr/bin
    uninstall resa-desktop
fi
uninstall resa
test -s "$HOME/.config/resa/config.json"
sha256sum "$HOME/.config/resa/config.json" > "$HOME/before"
if [[ -s /previous/VERSION ]]; then
    previous=$(cat /previous/VERSION)
    if [[ $1 == cli ]]; then
        install_packages /previous/*.deb
    else
        install_packages /previous/resa*
        VERSION=$previous start_desktop /usr/bin
    fi
    VERSION=$previous start_cli /usr/bin
    sha256sum "$HOME/.config/resa/config.json" > "$HOME/before"
fi
if [[ $1 == cli ]]; then
    install_packages "${core[@]}"
else
    install_packages "${core[@]}" "${desktop[@]}"
fi
sha256sum -c "$HOME/before"
for name in resa resa-desktop; do
    if [[ $1 == cli && $name == resa-desktop ]]; then continue; fi
    licenses=/usr/share/licenses/$name
    [[ $(find "$licenses" -type f | wc -l) == 1 ]]
    file=$licenses/THIRD-PARTY.txt
    test -s "$file"
    if [[ $name == resa ]]; then
        grep -q 'resa-matcher' "$file"
        if grep -q 'Lucide and Feather icons' "$file"; then exit 1; fi
    else
        grep -q 'Lucide and Feather icons' "$file"
        if grep -q 'resa-matcher' "$file"; then exit 1; fi
    fi
done
start_cli /usr/bin
if [[ $1 == cli ]]; then
    uninstall resa
    tar -C "$HOME" -xzf ./resa-*-linux-*.tar.gz
    start_cli "$HOME"
else
    grep -Fx 'Exec="/usr/bin/resa" gui' /usr/share/applications/resa.desktop
    test -s /usr/share/icons/hicolor/scalable/apps/resa.svg
    start_desktop /usr/bin
    uninstall resa-desktop
    start_cli /usr/bin
    uninstall resa
fi
for path in bin/resa bin/resa-core bin/resa-desktop share/applications/resa.desktop share/icons/hicolor/scalable/apps/resa.svg; do
    [[ ! -e /usr/$path ]]
done
test -s "$HOME/.config/resa/config.json"
