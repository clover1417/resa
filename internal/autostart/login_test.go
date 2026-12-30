package autostart

import (
	"os"
	"path/filepath"
	"testing"
)

func TestWindowsLoginPath(t *testing.T) {
	dir := filepath.Join(t.TempDir(), "Resa portable")
	desktop := filepath.Join(dir, "resa-desktop.exe")
	core := filepath.Join(dir, "resa-core.exe")
	if err := os.MkdirAll(desktop, 0700); err != nil {
		t.Fatal(err)
	}
	for _, name := range []string{core, filepath.Join(dir, "resa.exe")} {
		if err := os.WriteFile(name, nil, 0600); err != nil {
			t.Fatal(err)
		}
	}
	if got := windowsLoginPath(dir); got != core {
		t.Errorf("directory mistaken for desktop: %s", got)
	}
	if err := os.Remove(desktop); err != nil {
		t.Fatal(err)
	}
	if got := windowsLoginPath(dir); got != core {
		t.Errorf("terminal only: got %s, want %s", got, core)
	}
	if err := os.WriteFile(desktop, nil, 0600); err != nil {
		t.Fatal(err)
	}
	if got := windowsLoginPath(dir); got != desktop {
		t.Errorf("desktop installed: got %s, want %s", got, desktop)
	}
}

func TestWindowsLoginOwnership(t *testing.T) {
	dir := filepath.Join("Program Files", "Resa")
	desktop := filepath.Join(dir, "resa-desktop.exe")
	legacy := filepath.Join(dir, "resa.exe")
	for _, tc := range []struct {
		exe  string
		want bool
	}{
		{legacy, true},
		{filepath.Join(dir, "RESA-CORE.EXE"), true},
		{desktop, true},
		{filepath.Join("Elsewhere", "resa.exe"), false},
		{filepath.Join(dir, "other.exe"), false},
	} {
		if ownsWindowsLogin(desktop, []string{tc.exe, "--start", "--hidden"}) != tc.want {
			t.Errorf("unexpected ownership for %s", tc.exe)
		}
	}
	for _, args := range [][]string{nil, {legacy}, {legacy, "--start", "--hidden", "extra"}, {legacy, "run", "--hidden"}} {
		if ownsWindowsLogin(desktop, args) {
			t.Errorf("unexpected ownership for %q", args)
		}
	}
}
