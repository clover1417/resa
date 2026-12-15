package autostart

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"

	"github.com/clover1417/resa/internal/constants"
)

const desktopTemplate = `[Desktop Entry]
Name=Resa
Comment=Automatically start Resa at user login
Type=Application
Exec=%s
Icon=resa
X-GNOME-Autostart-enabled=true
`

const launchFlags = " --start --hidden"

func (m Manager) IsEnabled() (bool, error) {
	p, err := getDesktopPath()
	if err != nil {
		return false, err
	}
	data, err := os.ReadFile(p)
	if os.IsNotExist(err) {
		return false, nil
	}
	if err != nil {
		return false, fmt.Errorf("read autostart entry: %w", err)
	}
	path, err := getExecPath()
	if err != nil {
		return false, err
	}
	quoted := fmt.Sprintf("%q", path) + launchFlags
	var main, matches bool
	for line := range strings.Lines(string(data)) {
		line = strings.TrimSpace(line)
		if strings.HasPrefix(line, "[") {
			main = line == "[Desktop Entry]"
			continue
		}
		if !main {
			continue
		}
		key, value, _ := strings.Cut(line, "=")
		switch key {
		case "Exec":
			matches = value == quoted || (!strings.ContainsAny(path, " \t\n") && value == path+launchFlags)
		case "Hidden":
			if value == "true" {
				return false, nil
			}
		case "X-GNOME-Autostart-enabled":
			if value == "false" {
				return false, nil
			}
		}
	}
	return matches, nil
}

func (m Manager) Enable() error {
	if enabled, err := m.IsEnabled(); err != nil || enabled {
		return err
	}
	p, err := getDesktopPath()
	if err != nil {
		return err
	}
	path, err := getExecPath()
	if err != nil {
		return err
	}
	dir := filepath.Dir(p)
	if err := os.MkdirAll(dir, 0755); err != nil {
		return fmt.Errorf("create autostart dir: %w", err)
	}
	f, err := os.CreateTemp(dir, ".resa-*")
	if err != nil {
		return fmt.Errorf("create autostart file: %w", err)
	}
	defer os.Remove(f.Name())
	_, writeErr := fmt.Fprintf(f, desktopTemplate, fmt.Sprintf("%q", path)+launchFlags)
	closeErr := f.Close()
	if writeErr != nil {
		return fmt.Errorf("write autostart file: %w", writeErr)
	}
	if closeErr != nil {
		return fmt.Errorf("close autostart file: %w", closeErr)
	}
	if err := os.Rename(f.Name(), p); err != nil {
		return fmt.Errorf("replace autostart file: %w", err)
	}
	return nil
}

func (m Manager) Disable() error {
	if enabled, err := m.IsEnabled(); err != nil || !enabled {
		return err
	}
	p, err := getDesktopPath()
	if err != nil {
		return err
	}
	if err := os.Remove(p); err != nil {
		return fmt.Errorf("remove autostart file: %w", err)
	}
	return nil
}

func getDesktopPath() (string, error) {
	dir, err := os.UserConfigDir()
	if err != nil {
		return "", fmt.Errorf("get config directory: %w", err)
	}
	return filepath.Join(dir, "autostart", constants.AppName+"-autostart.desktop"), nil
}

// ImportLauncher leaves disabled entries, desktop actions and unrelated
// executables alone. Write the replacement before retiring the old entry.
func ImportLauncher() error {
	dst, err := getDesktopPath()
	if err != nil {
		return err
	}
	old := filepath.Join(filepath.Dir(dst), "Zen-autostart.desktop")
	data, err := os.ReadFile(old)
	if os.IsNotExist(err) {
		return nil
	}
	if err != nil {
		return err
	}
	var main, match bool
	for line := range strings.Lines(string(data)) {
		line = strings.TrimSpace(line)
		if strings.HasPrefix(line, "[") {
			main = line == "[Desktop Entry]"
			continue
		}
		if !main {
			continue
		}
		key, value, _ := strings.Cut(line, "=")
		switch key {
		case "Hidden":
			if value == "true" {
				return nil
			}
		case "X-GNOME-Autostart-enabled":
			if value == "false" {
				return nil
			}
		case "Exec":
			value = strings.TrimSpace(value)
			var executable string
			if strings.HasPrefix(value, `"`) {
				path, rest, ok := strings.Cut(value[1:], `"`)
				if !ok || rest != "" && rest[0] != ' ' && rest[0] != '\t' {
					return nil
				}
				executable = path
			} else if fields := strings.Fields(value); len(fields) > 0 {
				executable = fields[0]
			}
			name := filepath.Base(executable)
			match = name == "zen" || name == "zen-qt"
		}
	}
	if !match {
		return nil
	}
	m := Manager{}
	if _, err := os.Lstat(dst); err == nil {
		if enabled, err := m.IsEnabled(); err != nil || !enabled {
			return err
		}
	} else if !os.IsNotExist(err) {
		return err
	}
	if err := m.Enable(); err != nil {
		return fmt.Errorf("import autostart: %w", err)
	}
	return os.Remove(old)
}
