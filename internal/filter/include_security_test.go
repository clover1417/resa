package filter

import (
	"net/url"
	"testing"
)

func TestIncludeRequiresSameOrigin(t *testing.T) {
	base, _ := url.Parse("https://list.test/root")
	for _, target := range []string{"http://list.test/unsafe", "//other.test/file"} {
		if _, err := resolveInclude(base, target); err == nil {
			t.Errorf("accepted %s", target)
		}
	}
}
