package sysproxy

import (
	"errors"
	"fmt"
	"maps"
	"strings"
)

type journal struct {
	URL      string
	Services map[string]map[string]any
	Disable  map[string]bool
}

func isAdminPrivilegesError(out []byte) bool {
	for line := range strings.Lines(string(out)) {
		message := strings.TrimPrefix(strings.TrimSpace(line), "** Error: ")
		if strings.EqualFold(strings.TrimSuffix(message, "."), "Command requires admin privileges") {
			return true
		}
	}
	return false
}

// listed looks for a service in the output of networksetup -listallnetworkservices.
func listed(services []byte, name string) bool {
	for line := range strings.Lines(string(services)) {
		if line = strings.TrimSuffix(line, "\n"); line == name || line == "*"+name {
			return true
		}
	}
	return false
}

func resaPAC(url string) bool {
	return strings.HasPrefix(url, "http://127.0.0.1:") && strings.Contains(url, "/proxy.pac?v=")
}

func enabled(value any) bool {
	return fmt.Sprint(value) == "1"
}

func (j *journal) commands(id, name string, current map[string]any, install bool) ([][]string, error) {
	url, _ := current["ProxyAutoConfigURLString"].(string)
	active := enabled(current["ProxyAutoConfigEnable"])
	next := maps.Clone(current)
	if install {
		if active && resaPAC(url) {
			return nil, errors.New("another Resa proxy is configured")
		}
		j.Services[id] = enablePAC(next, j.URL)
		if resaPAC(url) {
			// Left over from last time, because networksetup can't remove a URL. Nothing answers there anymore.
			delete(j.Services[id], "ProxyAutoConfigURLString")
		}
	} else if !restorePAC(next, j.Services[id], j.URL) {
		// A restore can stop between setting a saved URL and switching it off.
		if j.Disable[id] && active && url == j.Services[id]["ProxyAutoConfigURLString"] {
			return [][]string{{"-setautoproxystate", name, "off"}}, nil
		}
		return nil, nil
	}

	var cmds [][]string
	switchState := func(flag string, was, want bool) {
		if was == want {
			return
		}
		state := "off"
		if want {
			state = "on"
		}
		cmds = append(cmds, []string{flag, name, state})
	}
	web := func() {
		switchState("-setwebproxystate", enabled(current["HTTPEnable"]), enabled(next["HTTPEnable"]))
		switchState("-setsecurewebproxystate", enabled(current["HTTPSEnable"]), enabled(next["HTTPSEnable"]))
	}
	// Keep our URL as proof of ownership throughout changes to the web proxies.
	if !install {
		web()
	}
	want, _ := next["ProxyAutoConfigURLString"].(string)
	on := want != "" && enabled(next["ProxyAutoConfigEnable"])
	if want != "" && want != url {
		cmds = append(cmds, []string{"-setautoproxyurl", name, want})
		active = true
		if !on {
			if j.Disable == nil {
				j.Disable = make(map[string]bool)
			}
			j.Disable[id] = true
		}
	}
	switchState("-setautoproxystate", active, on)
	if install {
		web()
	}
	return cmds, nil
}

func pacSettings(url string) map[string]any {
	return map[string]any{"HTTPEnable": 0, "HTTPSEnable": 0, "ProxyAutoConfigEnable": 1, "ProxyAutoConfigURLString": url}
}

func enablePAC(current map[string]any, url string) map[string]any {
	old := make(map[string]any)
	for k, value := range pacSettings(url) {
		if prior, ok := current[k]; ok {
			old[k] = prior
		}
		current[k] = value
	}
	return old
}

func restorePAC(current, old map[string]any, url string) bool {
	if old == nil || current["ProxyAutoConfigURLString"] != url {
		return false
	}
	for k, expected := range pacSettings(url) {
		// The plist decoder can return unsigned numbers. Keep any value changed by the user.
		if fmt.Sprint(current[k]) != fmt.Sprint(expected) {
			continue
		}
		if prior, ok := old[k]; ok {
			current[k] = prior
		} else {
			delete(current, k)
		}
	}
	return true
}
