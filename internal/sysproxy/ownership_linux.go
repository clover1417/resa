package sysproxy

import (
	"errors"
	"fmt"
	"log"
	"net"
	"regexp"
	"strings"
	"syscall"
	"time"
)

var localPAC = regexp.MustCompile(`^http://(127\.0\.0\.1:[0-9]{1,5})/proxy\.pac\?v=[0-9]+$`)

type desktopProxy struct {
	name      string
	read      func() (mode, url string, err error)
	auto      string
	clear     func() error
	secondary bool
}

func desktops() []desktopProxy {
	var out []desktopProxy
	switch detectDesktopEnvironment() {
	case "kde":
		out = append(out, desktopProxy{name: "KDE", read: readKDE, auto: "2", clear: unsetKDEProxy})
		if !binaryExists("gsettings") {
			return out
		}
	case "gnome", "xfce":
	default:
		return nil
	}
	return append(out, desktopProxy{name: "GNOME", read: readGnome, auto: "auto", clear: unsetGnomeProxy, secondary: len(out) > 0})
}

// KDE also writes GSettings for browsers that ignore kioslaverc. Its
// schema may be missing even when the gsettings executable is present.
func (d desktopProxy) settingsError(err error) error {
	if d.secondary && err != nil {
		log.Printf("warning: %s proxy on KDE: %v", d.name, err)
		return nil
	}
	return err
}

func readKDE() (string, string, error) {
	tool := "kreadconfig6"
	if !binaryExists(tool) {
		tool = "kreadconfig5"
	}
	return readPair(func(k string) ([]byte, error) {
		return runCmdWithTimeout(tool, "--file", "kioslaverc", "--group", "Proxy Settings", "--key", k)
	}, "ProxyType", "Proxy Config Script")
}

func readGnome() (string, string, error) {
	return readPair(func(k string) ([]byte, error) {
		return runCmdWithTimeout("gsettings", "get", "org.gnome.system.proxy", k)
	}, "mode", "autoconfig-url")
}

func readPair(get func(string) ([]byte, error), key, urlKey string) (string, string, error) {
	mode, err := get(key)
	if err != nil {
		return "", "", fmt.Errorf("read %s: %w (%s)", key, err, mode)
	}
	u, err := get(urlKey)
	if err != nil {
		return "", "", fmt.Errorf("read %s: %w (%s)", urlKey, err, u)
	}
	return strings.Trim(strings.TrimSpace(string(mode)), "'"), strings.Trim(strings.TrimSpace(string(u)), "'"), nil
}

// Recover only removes a Resa PAC after an explicit connection refusal.
// On startup a live peer is harmless; before starting it is a conflict.
func Recover(starting bool) error {
	var errs []error
	for _, d := range desktops() {
		mode, u, err := d.read()
		if err != nil {
			errs = append(errs, d.settingsError(err))
			continue
		}
		match := localPAC.FindStringSubmatch(u)
		if mode != d.auto || match == nil {
			continue
		}
		c, err := net.DialTimeout("tcp", match[1], time.Second)
		switch {
		case err == nil:
			c.Close()
			if starting {
				return fmt.Errorf("%s system proxy already points to another live Resa instance at %s; stop it first", d.name, match[1])
			}
		case errors.Is(err, syscall.ECONNREFUSED):
			errs = append(errs, d.settingsError(d.clear()))
		default:
			errs = append(errs, fmt.Errorf("check Resa PAC: %w", err))
		}
	}
	return errors.Join(errs...)
}

func clearOwned(url string) error {
	var errs []error
	for _, d := range desktops() {
		mode, current, err := d.read()
		if err != nil {
			errs = append(errs, d.settingsError(err))
			continue
		}
		if current == url && (mode == d.auto || mode == "none" || mode == "0" || mode == "") {
			errs = append(errs, d.settingsError(d.clear()))
		}
	}
	return errors.Join(errs...)
}
