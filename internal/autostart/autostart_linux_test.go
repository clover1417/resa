package autostart

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestEnableReplacesUpstreamLauncher(t *testing.T) {
	t.Setenv("XDG_CONFIG_HOME", t.TempDir())
	t.Setenv("RESA_EXEC_PATH", "/home/user/My Apps/resa")
	p, err := getDesktopPath()
	if err != nil {
		t.Fatal(err)
	}
	if err := os.MkdirAll(filepath.Dir(p), 0700); err != nil {
		t.Fatal(err)
	}
	const old = "[Desktop Entry]\nExec=\"/home/user/.local/bin/zen\" --start --hidden\n"
	if err := os.WriteFile(p, []byte(old), 0600); err != nil {
		t.Fatal(err)
	}
	m := Manager{}
	if on, err := m.IsEnabled(); err != nil || on {
		t.Errorf("upstream entry: enabled=%t err=%v, want false, nil", on, err)
	}
	if err := m.Enable(); err != nil {
		t.Fatal(err)
	}
	data, err := os.ReadFile(p)
	if err != nil || !strings.Contains(string(data), `Exec="/home/user/My Apps/resa" --start --hidden`) {
		t.Fatalf("entry=%q err=%v", data, err)
	}
	if on, err := m.IsEnabled(); err != nil || !on {
		t.Fatalf("new entry: enabled=%t err=%v, want true, nil", on, err)
	}
}

func TestAutostartChecksDesktopEntry(t *testing.T) {
	t.Setenv("XDG_CONFIG_HOME", t.TempDir())
	p, err := getDesktopPath()
	if err != nil {
		t.Fatal(err)
	}
	if err := os.MkdirAll(filepath.Dir(p), 0700); err != nil {
		t.Fatal(err)
	}
	const command = "Exec=/bin/resa --start --hidden"
	tests := []struct {
		name        string
		path        string
		entry       string
		wantEnabled bool
	}{
		{"unquoted path", "/bin/resa", command, true},
		{"unquoted space", "/My Apps/resa", "Exec=/My Apps/resa --start --hidden", false},
		{"missing flags", "/bin/resa", "Exec=/bin/resa", false},
		{"disabled", "/bin/resa", command + "\nHidden=true", false},
		{"disabled in gnome", "/bin/resa", command + "\nX-GNOME-Autostart-enabled=false", false},
		{"desktop action", "/bin/resa", "[Desktop Action Show]\n" + command, false},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			t.Setenv("RESA_EXEC_PATH", tt.path)
			data := "[Desktop Entry]\n" + tt.entry + "\n"
			if err := os.WriteFile(p, []byte(data), 0600); err != nil {
				t.Fatal(err)
			}
			m := Manager{}
			if got, err := m.IsEnabled(); err != nil || got != tt.wantEnabled {
				t.Errorf("enabled=%t err=%v, want %t, nil", got, err, tt.wantEnabled)
			}
			var err error
			if tt.wantEnabled {
				err = m.Enable()
			} else {
				err = m.Disable()
			}
			if err != nil {
				t.Fatal(err)
			}
			if got, err := os.ReadFile(p); err != nil || string(got) != data {
				t.Errorf("entry=%q err=%v, want unchanged %q", got, err, data)
			}
		})
	}
}

func TestImportLauncherLeavesOtherEntriesAlone(t *testing.T) {
	tests := []struct{ name, entry string }{
		{"unrelated", "Exec=/opt/zen-browser --hidden"},
		{"argument", "Exec=/usr/bin/editor zen"},
		{"action", "[Desktop Action Start]\nExec=zen"},
		{"disabled", "Exec=zen-qt\nHidden=true"},
		{"disabled in gnome", "Exec=zen\nX-GNOME-Autostart-enabled=false"},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			root := t.TempDir()
			t.Setenv("XDG_CONFIG_HOME", root)
			path := filepath.Join(root, "autostart", "Zen-autostart.desktop")
			if err := os.MkdirAll(filepath.Dir(path), 0700); err != nil {
				t.Fatal(err)
			}
			data := "[Desktop Entry]\n" + tt.entry + "\n"
			if err := os.WriteFile(path, []byte(data), 0600); err != nil {
				t.Fatal(err)
			}
			if err := ImportLauncher(); err != nil {
				t.Fatal(err)
			}
			if got, err := os.ReadFile(path); err != nil || string(got) != data {
				t.Fatalf("old entry=%q err=%v, want unchanged", got, err)
			}
			if enabled, err := (Manager{}).IsEnabled(); err != nil || enabled {
				t.Errorf("enabled=%t err=%v, want false, nil", enabled, err)
			}
		})
	}
}
