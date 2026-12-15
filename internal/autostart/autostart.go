package autostart

import (
	"fmt"
	"os"
	"path/filepath"
	"runtime"
)

// Manager manages automatic startup of the app on user login.
type Manager struct{}

func getExecPath() (string, error) {
	if path := os.Getenv("RESA_EXEC_PATH"); path != "" {
		return path, nil
	}
	execPath, err := os.Executable()
	if err != nil {
		return "", fmt.Errorf("get executable path: %w", err)
	}
	name := "resa"
	if runtime.GOOS == "windows" {
		name += ".exe"
	}
	return filepath.Join(filepath.Dir(execPath), name), nil
}
