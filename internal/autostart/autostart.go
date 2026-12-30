package autostart

import (
	"fmt"
	"os"
	"path/filepath"
	"runtime"
	"strings"
)

// Manager manages automatic startup of the app on user login.
type Manager struct{}

func getExecPath() (string, error) {
	if path := os.Getenv("RESA_EXEC_PATH"); path != "" {
		if runtime.GOOS == "windows" && strings.EqualFold(filepath.Base(path), "resa.exe") {
			return windowsLoginPath(filepath.Dir(path)), nil
		}
		return path, nil
	}
	execPath, err := os.Executable()
	if err != nil {
		return "", fmt.Errorf("get executable path: %w", err)
	}
	name := "resa"
	if runtime.GOOS == "windows" {
		return windowsLoginPath(filepath.Dir(execPath)), nil
	}
	if runtime.GOOS == "darwin" {
		// Keep the login item valid when brew changes the Cellar version.
		if prefix, _, ok := strings.Cut(execPath, "/Cellar/resa/"); ok {
			stable := filepath.Join(prefix, "opt/resa/libexec/Resa.app/Contents/MacOS/Resa")
			if _, err := os.Stat(stable); err == nil {
				return stable, nil
			}
		}
		name = "Resa"
	}
	return filepath.Join(filepath.Dir(execPath), name), nil
}

func windowsLoginPath(dir string) string {
	desktop := filepath.Join(dir, "resa-desktop.exe")
	if info, err := os.Stat(desktop); err == nil && info.Mode().IsRegular() {
		return desktop
	}
	return filepath.Join(dir, "resa-core.exe")
}

func ownsWindowsLogin(path string, args []string) bool {
	if len(args) != 3 || args[1] != "--start" || args[2] != "--hidden" {
		return false
	}
	// The desktop may have been added or removed since startup was enabled.
	for _, name := range []string{"resa.exe", "resa-desktop.exe", "resa-core.exe"} {
		if strings.EqualFold(args[0], filepath.Join(filepath.Dir(path), name)) {
			return true
		}
	}
	return strings.EqualFold(args[0], path)
}
