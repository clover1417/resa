package sysproxy

import (
	"bytes"
	_ "embed"
	"encoding/json"
	"strings"
	"text/template"

	"github.com/clover1417/resa/internal/constants"
)

var (
	// The local endpoint check comes before the exclusions so that excluding a
	// parent domain (e.g. resa.invalid) cannot route it DIRECT, where nothing
	// answers for it. Its branch also carries no "; DIRECT" fallback: a direct
	// connection to the endpoint can only fail, and failing fast beats a
	// doomed dial.
	pacTemplate = template.Must(
		template.New("pac").Parse(`function FindProxyForURL(url, host) {
	host = host.toLowerCase().replace(/\.+$/, '');
	if (host == "{{.LocalEndpointHost}}") {
		return "PROXY 127.0.0.1:{{.ProxyPort}}";
	}
	var excludedHosts = {{.ExcludedHosts}};
	for (var i = 0; i < excludedHosts.length; i++) {
		var domain = excludedHosts[i];
		if (host == domain || dnsDomainIs(host, '.' + domain)) {
			return "DIRECT";
		}
	}
	return "PROXY 127.0.0.1:{{.ProxyPort}}; DIRECT";
}`))
	directPAC = []byte(`function FindProxyForURL(url, host) { return "DIRECT"; }`)

	//go:embed exclusions/common.txt
	commonExcludedHosts []byte
)

// renderPac returns the PAC file content for the given proxy port and user-configured excluded hosts.
func renderPac(proxyPort int, userConfiguredExcludedHosts []string) []byte {
	excluded, _ := json.Marshal(buildExcludedHosts(userConfiguredExcludedHosts))
	var buf bytes.Buffer
	pacTemplate.Execute(&buf, struct {
		ProxyPort         int
		LocalEndpointHost string
		ExcludedHosts     string
	}{
		ProxyPort:         proxyPort,
		LocalEndpointHost: constants.LocalEndpointHost,
		ExcludedHosts:     string(excluded),
	})
	return buf.Bytes()
}

// buildExcludedHosts returns a list of hosts that should be excluded from being proxied.
// It combines common, platform-specific, and user-configured excluded hosts.
func buildExcludedHosts(userConfiguredExcludedHosts []string) []string {
	var excludedHosts []string

	processList := func(data []byte) {
		for _, line := range bytes.Split(data, []byte("\n")) {
			if hashIndex := bytes.IndexByte(line, '#'); hashIndex != -1 {
				line = line[:hashIndex]
			}
			line = bytes.TrimSpace(line)
			if len(line) == 0 {
				continue
			}
			excludedHosts = append(excludedHosts, string(line))
		}
	}

	processList(commonExcludedHosts)
	processList(platformSpecificExcludedHosts)
	for _, host := range userConfiguredExcludedHosts {
		domain := strings.Trim(strings.TrimPrefix(strings.TrimSpace(host), "*."), ".")
		if domain != "" {
			excludedHosts = append(excludedHosts, strings.ToLower(domain))
		}
	}

	return excludedHosts
}
