package sysproxy

import (
	"maps"
	"testing"
)

func TestRestoreNetworkService(t *testing.T) {
	for _, prior := range []map[string]any{
		{}, {"HTTPEnable": 1, "HTTPSProxy": "lan", "ProxyAutoConfigEnable": 0, "ProxyAutoConfigURLString": "old"},
	} {
		current := maps.Clone(prior)
		saved := enablePAC(current, "ours")
		current["HTTPEnable"] = uint64(0)
		if !restorePAC(current, saved, "ours") || !maps.Equal(current, prior) {
			t.Fatalf("restore: %v want %v", current, prior)
		}
		saved = enablePAC(current, "ours")
		current["ProxyAutoConfigURLString"] = "theirs"
		if restorePAC(current, saved, "ours") || current["ProxyAutoConfigURLString"] != "theirs" {
			t.Fatal("overwrote new owner")
		}
	}
}
