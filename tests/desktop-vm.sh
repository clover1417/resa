#!/bin/bash
# Only run in a fresh hosted VM, inside its private X server and D-Bus session.
set -euo pipefail
[[ ${GITHUB_ACTIONS:-} == true && ${RUNNER_ENVIRONMENT:-} == github-hosted && $HOME == "$RUNNER_TEMP/desktop" ]]
systemd-detect-virt --vm
export XDG_CURRENT_DESKTOP=XFCE XDG_SESSION_TYPE=x11
export XDG_CONFIG_HOME="$HOME/.config" XDG_DATA_HOME="$HOME/.local/share" XDG_CACHE_HOME="$HOME/.cache"
export XDG_RUNTIME_DIR="$HOME/runtime" GSETTINGS_BACKEND=dconf
mkdir -m700 "$XDG_RUNTIME_DIR"
mkdir -p "$XDG_CONFIG_HOME/resa" "$XDG_DATA_HOME/resa/certs" pictures
xfce4-session >"$HOME/xfce.log" 2>&1 &
timeout 45 bash -c 'until pgrep -x xfwm4 && pgrep -x xfdesktop && wmctrl -m | grep -iq xfwm; do sleep 1; done'
export SSL_CERT_FILE="$XDG_DATA_HOME/resa/certs/rootCA.pem"
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -days 2 \
    -subj '/CN=Resa Personal CA' -addext 'basicConstraints=critical,CA:TRUE,pathlen:0' \
    -keyout "$XDG_DATA_HOME/resa/certs/rootCA-key.pem" -out "$SSL_CERT_FILE"
cat > "$XDG_CONFIG_HOME/resa/config.json" <<'JSON'
{"locale":"en-US","certmanager":{"caInstalled":true},"filter":{"filterLists":[],"rules":["||ads.example.org^$script"]}}
JSON
schema=org.gnome.system.proxy
gsettings set "$schema" mode manual
[[ $(gsettings get "$schema" mode) == "'manual'" ]]
gsettings set "$schema" autoconfig-url https://office.example/proxy.pac
gsettings set "$schema.http" host proxy.office.example
gsettings set "$schema.http" port 8123
snapshot() { gsettings list-recursively "$schema" | sort; }
snapshot > "$HOME/before"
resa gui >"$HOME/resa.log" 2>&1 &
trap 'scrot -o pictures/last.png || true; cat "$HOME/resa.log"; resa quit || true' EXIT
win=$(timeout 30 xdotool search --sync --onlyvisible --name '^Resa$' | head -1)
xdotool windowactivate --sync "$win"
wait_state() {
    for _ in {1..100}; do
        state=$(resa status --json)
        if jq -e --arg goal "$1" '.state == $goal and .running != false' <<< "$state"; then return; fi
        sleep .2
    done
    echo "$state"; exit 1
}
wait_state off
sleep 1
xdotool key ctrl+space
wait_state on
[[ $(gsettings get "$schema" mode) == "'auto'" ]]
pac=$(jq -r .pac <<< "$state")
[[ $(gsettings get "$schema" autoconfig-url) == "'$pac'" ]]
address=$(curl --noproxy '*' -fsS "$pac" | sed -n 's/.*PROXY \(127\.0\.0\.1:[0-9]*\);.*/\1/p')
[[ $address == "127.0.0.1:$(jq -r .activePort <<< "$state")" ]]
code=$(curl --noproxy '' --proxy "http://$address" -sS -H 'Sec-Fetch-Dest: script' \
    -o "$HOME/reply" -w '%{http_code}' http://ads.example.org/player.js)
[[ $code == 403 && $(cat "$HOME/reply") == 'Blocked by Resa' ]]
resa status --json | jq -e '.blocked == 1'
sleep 1
scrot pictures/blocked.png
xdotool windowactivate --sync "$win" key ctrl+space
wait_state off
snapshot > "$HOME/after"
diff -u "$HOME/before" "$HOME/after"
[[ ! -e "$XDG_DATA_HOME/resa/proxy-owner.json" ]]
scrot pictures/restored.png
xdotool key ctrl+q
