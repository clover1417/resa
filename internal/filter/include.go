package filter

import (
	"fmt"
	"net/url"
	"strings"
)

func resolveInclude(base *url.URL, after string) (includeURL string, err error) {
	target := strings.TrimSpace(after)
	if target == "" {
		return "", fmt.Errorf("empty !#include")
	}
	absURL, err := resolveURL(base, target)
	if err != nil {
		return "", fmt.Errorf("resolve %q with base %q: %w", target, base, err)
	}
	if base != nil && (base.Scheme != absURL.Scheme || !sameHost(base, absURL)) {
		return "", fmt.Errorf("forbidden cross-origin include %q with base %q", absURL.String(), base.String())
	}
	return absURL.String(), nil
}

func resolveURL(base *url.URL, raw string) (*url.URL, error) {
	u, err := url.Parse(raw)
	if err != nil {
		return nil, fmt.Errorf("invalid url/path %q: %w", raw, err)
	}

	if u.IsAbs() {
		return u, nil
	}

	if base == nil {
		return nil, fmt.Errorf("%q is relative but base url is empty", raw)
	}

	resolved := base.ResolveReference(u)
	return resolved, nil
}

func sameHost(a, b *url.URL) bool {
	return strings.EqualFold(a.Host, b.Host)
}
