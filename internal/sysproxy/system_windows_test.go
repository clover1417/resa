package sysproxy

import (
	"fmt"
	"os"
	"testing"
	"time"

	"golang.org/x/sys/windows/registry"
)

const (
	firstPAC = "http://127.0.0.1:12500/proxy.pac?v=1"
	otherPAC = "https://example.org/proxy.pac"
)

func TestSetPACPreservesExistingSettings(t *testing.T) {
	t.Parallel()
	tests := []struct {
		name   string
		manual uint32
		pac    string
	}{
		{"manual proxy", 1, ""},
		{"managed script", 0, otherPAC},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			t.Parallel()
			k := scratchKey(t)
			if err := k.SetDWordValue("ProxyEnable", tt.manual); err != nil {
				t.Fatal(err)
			}
			if err := k.SetStringValue("AutoConfigURL", tt.pac); err != nil {
				t.Fatal(err)
			}
			if err := setPAC(k, firstPAC); err == nil {
				t.Fatal("setPAC succeeded with another proxy active")
			}
			checkProxyValues(t, k, tt.pac, "")
			if got, _, err := k.GetIntegerValue("ProxyEnable"); err != nil || got != uint64(tt.manual) {
				t.Fatalf("ProxyEnable = %d, %v, want %d, nil", got, err, tt.manual)
			}
		})
	}
}

func TestClearPACChecksOwnership(t *testing.T) {
	t.Parallel()
	tests := []struct {
		name               string
		current, clearing  string
		wantURL, wantOwner string
		wantChanged        bool
	}{
		{"same session", firstPAC, firstPAC, "", "", true},
		{"different session", firstPAC, otherPAC, firstPAC, firstPAC, false},
		{"user changed script", otherPAC, firstPAC, otherPAC, "", false},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			t.Parallel()
			k := scratchKey(t)
			if err := setPAC(k, firstPAC); err != nil {
				t.Fatal(err)
			}
			checkProxyValues(t, k, firstPAC, firstPAC)
			if err := k.SetStringValue("AutoConfigURL", tt.current); err != nil {
				t.Fatal(err)
			}
			got, err := clearPAC(k, tt.clearing)
			if err != nil || got != tt.wantChanged {
				t.Fatalf("clearPAC = %t, %v, want %t, nil", got, err, tt.wantChanged)
			}
			checkProxyValues(t, k, tt.wantURL, tt.wantOwner)
		})
	}
}

func scratchKey(t *testing.T) registry.Key {
	t.Helper()
	name := fmt.Sprintf("Software\\ResaTest-%d-%d-%s", os.Getpid(), time.Now().UnixNano(), t.Name())
	k, existing, err := registry.CreateKey(registry.CURRENT_USER, name, registry.QUERY_VALUE|registry.SET_VALUE)
	if err != nil || existing {
		t.Fatalf("create temporary test key: existing = %t, err = %v", existing, err)
	}
	t.Cleanup(func() {
		k.Close()
		if err := registry.DeleteKey(registry.CURRENT_USER, name); err != nil {
			t.Error(err)
		}
	})
	return k
}

func checkProxyValues(t *testing.T, k registry.Key, wantURL, wantOwner string) {
	t.Helper()
	for key, want := range map[string]string{"AutoConfigURL": wantURL, ownerValue: wantOwner} {
		if got, err := readString(k, key); err != nil || got != want {
			t.Fatalf("%s = %q, %v, want %q, nil", key, got, err, want)
		}
	}
}
