package autostart

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestEnableReplacesUpstreamLauncher(t *testing.T) {
	t.Setenv("XDG_CONFIG_HOME", t.TempDir())
	t.Setenv("ZEN_EXEC_PATH", "/home/user/My Apps/zen-qt")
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
	if err != nil || !strings.Contains(string(data), `Exec="/home/user/My Apps/zen-qt" --start --hidden`) {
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
	const command = "Exec=/bin/zen-qt --start --hidden"
	tests := []struct {
		name        string
		path        string
		entry       string
		wantEnabled bool
	}{
		{"unquoted path", "/bin/zen-qt", command, true},
		{"unquoted space", "/My Apps/zen-qt", "Exec=/My Apps/zen-qt --start --hidden", false},
		{"missing flags", "/bin/zen-qt", "Exec=/bin/zen-qt", false},
		{"disabled", "/bin/zen-qt", command + "\nHidden=true", false},
		{"disabled in gnome", "/bin/zen-qt", command + "\nX-GNOME-Autostart-enabled=false", false},
		{"desktop action", "/bin/zen-qt", "[Desktop Action Show]\n" + command, false},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			t.Setenv("ZEN_EXEC_PATH", tt.path)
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
