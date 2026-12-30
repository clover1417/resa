package sysproxy

import "fmt"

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
