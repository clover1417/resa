package autostart

import (
	"fmt"
	"os"
	"path/filepath"
)

// Manager manages automatic startup of the app on user login.
type Manager struct{}

func getExecPath() (string, error) {
	if path := os.Getenv("ZEN_EXEC_PATH"); path != "" {
		return path, nil
	}
	execPath, err := os.Executable()
	if err != nil {
		return "", fmt.Errorf("get executable path: %w", err)
	}
	return filepath.Join(filepath.Dir(execPath), "zen-qt"), nil
}
