package filterliststore

import (
	"net/http"
	"testing"
)

func TestRedirectCannotDowngradeHTTPS(t *testing.T) {
	first, _ := http.NewRequest("GET", "https://list.test", nil)
	next, _ := http.NewRequest("GET", "http://list.test", nil)
	if httpClient.CheckRedirect(next, []*http.Request{first}) == nil {
		t.Fatal("followed an insecure redirect")
	}
}
