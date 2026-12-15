package sysproxy

import (
	_ "embed"
	"errors"
	"fmt"
	"log"
	"net"
	"regexp"
	"time"

	"golang.org/x/sys/windows"
	"golang.org/x/sys/windows/registry"
)

const (
	internetSettings = `Software\Microsoft\Windows\CurrentVersion\Internet Settings`
	ownerValue       = "ResaAutoConfigURL"
)

var (
	internetSetOption = windows.NewLazySystemDLL("wininet.dll").NewProc("InternetSetOptionW")
	localPAC          = regexp.MustCompile(`^http://(127\.0\.0\.1:[0-9]{1,5})/proxy\.pac\?v=[0-9]+$`)

	//go:embed exclusions/windows.txt
	platformSpecificExcludedHosts []byte
)

func setSystemProxy(url string) error {
	k, err := registry.OpenKey(registry.CURRENT_USER, internetSettings, registry.QUERY_VALUE|registry.SET_VALUE)
	if err != nil {
		return fmt.Errorf("open Internet Settings: %w", err)
	}
	defer k.Close()
	if err := setPAC(k, url); err != nil {
		return err
	}
	broadcastChange()
	return nil
}

func setPAC(k registry.Key, url string) error {
	manual, _, err := k.GetIntegerValue("ProxyEnable")
	if err != nil && !errors.Is(err, registry.ErrNotExist) {
		return fmt.Errorf("read ProxyEnable: %w", err)
	}
	existing, err := readString(k, "AutoConfigURL")
	if err != nil {
		return err
	}
	if manual != 0 || existing != "" {
		return errors.New("another system proxy is already configured")
	}
	if err := k.SetStringValue(ownerValue, url); err != nil {
		return fmt.Errorf("record Resa PAC: %w", err)
	}
	if err := k.SetStringValue("AutoConfigURL", url); err != nil {
		return fmt.Errorf("set AutoConfigURL: %w", err)
	}
	return nil
}

func clearOwned(url string) error {
	k, err := registry.OpenKey(registry.CURRENT_USER, internetSettings, registry.QUERY_VALUE|registry.SET_VALUE)
	if err != nil {
		return fmt.Errorf("open Internet Settings: %w", err)
	}
	defer k.Close()
	changed, err := clearPAC(k, url)
	if changed {
		broadcastChange()
	}
	return err
}

func clearPAC(k registry.Key, url string) (bool, error) {
	owner, err := readString(k, ownerValue)
	if err != nil || owner == "" || owner != url {
		return false, err
	}
	current, err := readString(k, "AutoConfigURL")
	if err != nil {
		return false, err
	}
	if current == url {
		if err := k.DeleteValue("AutoConfigURL"); err != nil {
			return false, fmt.Errorf("remove Resa PAC: %w", err)
		}
	}
	return current == url, k.DeleteValue(ownerValue)
}

func Recover(starting bool) error {
	k, err := registry.OpenKey(registry.CURRENT_USER, internetSettings, registry.QUERY_VALUE)
	if err != nil {
		return fmt.Errorf("open Internet Settings: %w", err)
	}
	defer k.Close()
	owner, err := readString(k, ownerValue)
	if err != nil || owner == "" {
		return err
	}
	current, err := readString(k, "AutoConfigURL")
	if err != nil {
		return err
	}
	if owner != current {
		return clearOwned(owner)
	}
	match := localPAC.FindStringSubmatch(owner)
	if match == nil {
		return nil
	}
	c, err := net.DialTimeout("tcp", match[1], time.Second)
	if errors.Is(err, windows.WSAECONNREFUSED) {
		return clearOwned(owner)
	}
	if err != nil {
		return fmt.Errorf("check Resa PAC: %w", err)
	}
	c.Close()
	if starting {
		return fmt.Errorf("a live Resa proxy is using %s", match[1])
	}
	return nil
}

func readString(k registry.Key, name string) (string, error) {
	value, _, err := k.GetStringValue(name)
	if errors.Is(err, registry.ErrNotExist) {
		return "", nil
	}
	if err != nil {
		return "", fmt.Errorf("read %s: %w", name, err)
	}
	return value, nil
}

func broadcastChange() {
	const settingsChanged, refresh = 39, 37
	for _, option := range []uintptr{settingsChanged, refresh} {
		if ok, _, err := internetSetOption.Call(0, option, 0, 0); ok == 0 {
			log.Printf("notify WinINet of settings change: %v", err)
		}
	}
}
