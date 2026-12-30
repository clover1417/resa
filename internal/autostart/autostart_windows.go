// autostart_windows.go provides autostart capabilities for Windows.
// To add the app to autostart, it creates a registry key under HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run.
//
// References:
// - https://learn.microsoft.com/en-us/windows/win32/setupapi/run-and-runonce-registry-keys

package autostart

import (
	"errors"
	"fmt"
	"log"

	"github.com/clover1417/resa/internal/constants"
	"golang.org/x/sys/windows"
	"golang.org/x/sys/windows/registry"
)

const (
	regKey  = constants.AppName
	regPath = `SOFTWARE\Microsoft\Windows\CurrentVersion\Run`
)

func (m Manager) IsEnabled() (bool, error) {
	return m.checkLogin(true)
}

func (m Manager) checkLogin(repair bool) (enabled bool, err error) {
	defer func() {
		if err != nil {
			log.Printf("error checking registry key: %s", err)
		}
	}()

	key, err := registry.OpenKey(registry.CURRENT_USER, regPath, registry.QUERY_VALUE)
	if errors.Is(err, registry.ErrNotExist) {
		return false, nil
	}
	if err != nil {
		return false, fmt.Errorf("open registry key: %w", err)
	}
	defer key.Close()

	execPath, err := getExecPath()
	if err != nil {
		return false, fmt.Errorf("get exec path: %w", err)
	}

	value, _, err := key.GetStringValue(regKey)
	switch {
	case errors.Is(err, registry.ErrNotExist) || errors.Is(err, registry.ErrUnexpectedType):
		return false, nil
	case err != nil:
		return false, fmt.Errorf("get string value: %w", err)
	}

	args, err := windows.DecomposeCommandLine(value)
	if err != nil || !ownsWindowsLogin(execPath, args) {
		return false, err
	}
	if repair && value != loginCommand(execPath) {
		return true, m.Enable()
	}
	return true, nil
}

func (m Manager) Enable() (err error) {
	defer func() {
		if err != nil {
			log.Printf("error enabling autostart: %s", err)
		}
	}()

	execPath, err := getExecPath()
	if err != nil {
		return fmt.Errorf("get exec path: %w", err)
	}

	key, _, err := registry.CreateKey(registry.CURRENT_USER, regPath, registry.SET_VALUE)
	if err != nil {
		return fmt.Errorf("open registry key: %w", err)
	}
	defer key.Close()

	cmd := loginCommand(execPath)

	if err := key.SetStringValue(regKey, cmd); err != nil {
		return fmt.Errorf("set string value: %w", err)
	}

	return nil
}

func (m Manager) Disable() (err error) {
	defer func() {
		if err != nil {
			log.Printf("error disabling autostart: %s", err)
		}
	}()

	if enabled, err := m.checkLogin(false); err != nil {
		return fmt.Errorf("check enabled: %w", err)
	} else if !enabled {
		return nil
	}

	key, err := registry.OpenKey(registry.CURRENT_USER, regPath, registry.SET_VALUE)
	if err != nil {
		return fmt.Errorf("open registry key: %w", err)
	}
	defer key.Close()

	if err := key.DeleteValue(regKey); err != nil {
		return fmt.Errorf("delete value: %w", err)
	}

	return nil
}

func loginCommand(path string) string {
	return windows.ComposeCommandLine([]string{path, "--start", "--hidden"})
}
