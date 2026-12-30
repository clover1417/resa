package sysproxy

import (
	"maps"
	"reflect"
	"testing"

	"howett.net/plist"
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

func TestProxyCommands(t *testing.T) {
	const name = "*Fred's $(echo Wi-Fi) \"\\"
	for _, pac := range []string{"", "disabled", "enabled"} {
		for _, web := range []bool{false, true} {
			for _, secure := range []bool{false, true} {
				j := journal{URL: "ours", Services: make(map[string]map[string]any)}
				prior := map[string]any{"HTTPProxy": "office", "HTTPPort": 8080}
				apply := [][]string{{"-setautoproxyurl", name, "ours"}}
				var restore [][]string
				if web {
					prior["HTTPEnable"] = uint64(1)
					apply = append(apply, []string{"-setwebproxystate", name, "off"})
					restore = append(restore, []string{"-setwebproxystate", name, "on"})
				}
				if secure {
					prior["HTTPSEnable"] = 1
					apply = append(apply, []string{"-setsecurewebproxystate", name, "off"})
					restore = append(restore, []string{"-setsecurewebproxystate", name, "on"})
				}
				if pac != "" {
					prior["ProxyAutoConfigURLString"] = "old"
					prior["ProxyAutoConfigEnable"] = 0
					restore = append(restore, []string{"-setautoproxyurl", name, "old"})
				}
				if pac == "enabled" {
					prior["ProxyAutoConfigEnable"] = uint64(1)
				} else {
					restore = append(restore, []string{"-setautoproxystate", name, "off"})
				}
				check := func(current map[string]any, install bool, want [][]string) {
					t.Helper()
					got, err := j.commands("id", name, current, install)
					if err != nil || !reflect.DeepEqual(got, want) {
						t.Fatalf("prior %v, current %v: got %v (%v), want %v", prior, current, got, err, want)
					}
					data, err := plist.Marshal(j, plist.BinaryFormat)
					if err != nil {
						t.Fatal(err)
					}
					j = journal{}
					if _, err := plist.Unmarshal(data, &j); err != nil {
						t.Fatal(err)
					}
				}
				check(prior, true, apply)
				check(prior, false, nil)
				check(pacSettings("ours"), false, restore)
				check(pacSettings("theirs"), false, nil)
				if pac == "disabled" {
					check(pacSettings("old"), false, [][]string{{"-setautoproxystate", name, "off"}})
				}
			}
		}
	}
}

func TestPartialProxyChange(t *testing.T) {
	j := journal{URL: "ours", Services: make(map[string]map[string]any)}
	old := pacSettings("old")
	old["HTTPEnable"], old["HTTPSEnable"] = 1, 1
	if _, err := j.commands("id", "Wi-Fi", old, true); err != nil {
		t.Fatal(err)
	}
	current := pacSettings("ours")
	current["HTTPSEnable"] = 1
	current["ProxyAutoConfigEnable"] = 0
	got, err := j.commands("id", "Renamed", current, false)
	want := [][]string{
		{"-setwebproxystate", "Renamed", "on"},
		{"-setautoproxyurl", "Renamed", "old"},
		{"-setautoproxystate", "Renamed", "off"},
	}
	if err != nil || !reflect.DeepEqual(got, want) {
		t.Fatalf("got %v (%v), want %v", got, err, want)
	}
	if got, err := j.commands("new", "Wi-Fi", current, false); err != nil || len(got) != 0 {
		t.Fatalf("touched a new service: %v (%v)", got, err)
	}
	other := pacSettings("http://127.0.0.1:8080/proxy.pac?v=2")
	if _, err := j.commands("id", "Wi-Fi", other, true); err == nil {
		t.Fatal("accepted another Resa proxy")
	}
}

func TestAdminPrivilegesError(t *testing.T) {
	for message, want := range map[string]bool{
		"** Error: Command requires admin privileges.\n": true,
		"Command requires ADMIN privileges.":             true,
		"** Error: The parameters were not valid.":       false,
		"No service named 'requires admin privileges'":   false,
		"exit status 14": false,
		"":               false,
	} {
		if isAdminPrivilegesError([]byte(message)) != want {
			t.Errorf("wrong privilege detection for %q", message)
		}
	}
}

func TestLeftoverURL(t *testing.T) {
	j := journal{URL: "http://127.0.0.1:2/proxy.pac?v=2", Services: make(map[string]map[string]any)}
	current := map[string]any{"ProxyAutoConfigURLString": "http://127.0.0.1:1/proxy.pac?v=1", "ProxyAutoConfigEnable": 0}
	if _, err := j.commands("id", "Wi-Fi", current, true); err != nil {
		t.Fatal(err)
	}
	got, err := j.commands("id", "Wi-Fi", pacSettings(j.URL), false)
	if want := [][]string{{"-setautoproxystate", "Wi-Fi", "off"}}; err != nil || !reflect.DeepEqual(got, want) {
		t.Fatalf("got %v (%v), want %v", got, err, want)
	}
}

func TestListedService(t *testing.T) {
	out := []byte("An asterisk (*) denotes that a network service is disabled.\nWi-Fi\n*Thunderbolt Bridge\n**starred\n")
	for name, want := range map[string]bool{"Wi-Fi": true, "Thunderbolt Bridge": true, "*starred": true, "Wi": false, "Office VPN": false, "": false} {
		if listed(out, name) != want {
			t.Errorf("listed(%q) = %v", name, !want)
		}
	}
}
