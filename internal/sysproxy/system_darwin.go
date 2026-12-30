package sysproxy

/*
#cgo LDFLAGS: -framework SystemConfiguration -framework CoreFoundation
#include <SystemConfiguration/SystemConfiguration.h>
#include <stdlib.h>

static void *readServices(int *size) {
    SCPreferencesRef prefs = SCPreferencesCreate(NULL, CFSTR("Resa"), NULL);
    if (!prefs) return NULL;
    SCNetworkSetRef set = SCNetworkSetCopyCurrent(prefs);
    CFArrayRef list = set ? SCNetworkSetCopyServices(set) : NULL;
    if (set) CFRelease(set);
    CFRelease(prefs);
    if (!list) return NULL;

    CFMutableDictionaryRef services = CFDictionaryCreateMutable(NULL, 0,
        &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
    for (CFIndex i = 0; i < CFArrayGetCount(list); i++) {
        SCNetworkServiceRef service = (SCNetworkServiceRef)CFArrayGetValueAtIndex(list, i);
        CFStringRef id = SCNetworkServiceGetServiceID(service);
        CFStringRef name = SCNetworkServiceGetName(service);
        if (!id || !name) continue;
        SCNetworkProtocolRef protocol = SCNetworkServiceCopyProtocol(service, kSCNetworkProtocolTypeProxies);
        if (!protocol) continue;
        CFDictionaryRef proxies = SCNetworkProtocolGetConfiguration(protocol);
        const void *keys[] = {CFSTR("Name"), CFSTR("Proxies")};
        const void *values[] = {name, proxies};
        CFDictionaryRef entry = CFDictionaryCreate(NULL, keys, values, proxies ? 2 : 1,
            &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
        CFDictionarySetValue(services, id, entry);
        CFRelease(entry);
        CFRelease(protocol);
    }
    CFRelease(list);
    CFDataRef d = CFPropertyListCreateData(NULL, services, kCFPropertyListBinaryFormat_v1_0, 0, NULL);
    CFRelease(services);
    if (!d) return NULL;
    *size = (int)CFDataGetLength(d);
    void *buf = malloc(*size);
    if (buf) CFDataGetBytes(d, CFRangeMake(0, *size), buf);
    CFRelease(d);
    return buf;
}
*/
import "C"

import (
	_ "embed"
	"errors"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"syscall"

	"github.com/clover1417/resa/internal/config"
	"howett.net/plist"
)

//go:embed exclusions/darwin.txt
var platformSpecificExcludedHosts []byte

func journalPath() string { return filepath.Join(config.DataDir, "proxy-owner.plist") }

func (j journal) save() error {
	data, err := plist.Marshal(j, plist.BinaryFormat)
	if err != nil {
		return err
	}
	f, err := os.CreateTemp(config.DataDir, ".proxy-*")
	if err != nil {
		return err
	}
	defer os.Remove(f.Name())
	if _, err = f.Write(data); err == nil {
		err = f.Sync()
	}
	closeErr := f.Close()
	if err != nil {
		return err
	}
	if closeErr != nil {
		return closeErr
	}
	return os.Rename(f.Name(), journalPath())
}

func setSystemProxy(url string) error {
	return changeProxy(url, true)
}

func Recover(_ bool) error { return clearOwned("") }

func clearOwned(url string) error { return changeProxy(url, false) }

func changeProxy(url string, install bool) error {
	// After a core crash the old helper may still be finishing its last command.
	lock, err := os.OpenFile(filepath.Join(config.DataDir, "proxy-owner.lock"), os.O_CREATE|os.O_RDWR, 0600)
	if err != nil {
		return err
	}
	defer lock.Close()
	if err := syscall.Flock(int(lock.Fd()), syscall.LOCK_EX); err != nil {
		return err
	}
	if !install {
		return restoreOwned(url)
	}
	if err := restoreOwned(""); err != nil {
		return err
	}
	return update(&journal{URL: url, Services: make(map[string]map[string]any)}, true)
}

func restoreOwned(url string) error {
	data, err := os.ReadFile(journalPath())
	if errors.Is(err, os.ErrNotExist) {
		return nil
	}
	if err != nil {
		return err
	}
	var j journal
	if _, err := plist.Unmarshal(data, &j); err != nil {
		return err
	}
	if url != "" && j.URL != url {
		return nil
	}
	if !resaPAC(j.URL) {
		return errors.New("invalid proxy recovery file")
	}
	if err := update(&j, false); err != nil {
		return err
	}
	return os.Remove(journalPath())
}

func update(j *journal, install bool) error {
	var length C.int
	data := C.readServices(&length)
	if data == nil {
		return errors.New("could not read network services")
	}
	defer C.free(data)
	var services map[string]struct {
		Name    string
		Proxies map[string]any
	}
	if _, err := plist.Unmarshal(C.GoBytes(data, length), &services); err != nil {
		return err
	}
	known, err := exec.Command(networksetup, "-listallnetworkservices").Output()
	if err != nil {
		return fmt.Errorf("could not list network services: %w", err)
	}
	var batch [][]string
	for id, service := range services {
		// One service networksetup can't change must not stop the others.
		if !listed(known, service.Name) {
			continue
		}
		p := service.Proxies
		if p == nil {
			p = make(map[string]any)
		}
		cmds, err := j.commands(id, service.Name, p, install)
		if err != nil {
			return err
		}
		batch = append(batch, cmds...)
	}
	if install && len(j.Services) == 0 {
		return errors.New("no network services with proxy settings")
	}
	if install || len(j.Disable) != 0 {
		if err := j.save(); err != nil {
			return err
		}
	}
	for i, args := range batch {
		out, err := exec.Command(networksetup, args...).CombinedOutput()
		if err != nil {
			if isAdminPrivilegesError(out) {
				return runElevated(batch[i:])
			}
			return fmt.Errorf("could not change proxy settings for %s: %w: %s", args[1], err, strings.TrimSpace(string(out)))
		}
	}
	return nil
}

const networksetup = "/usr/sbin/networksetup"

func runElevated(batch [][]string) error {
	var commands []string
	for _, args := range batch {
		words := []string{networksetup}
		for _, arg := range args {
			words = append(words, shellQuote(arg))
		}
		commands = append(commands, strings.Join(words, " "))
	}
	script := "do shell script " + appleScriptQuote(strings.Join(commands, " && ")) +
		" with administrator privileges with prompt \"Allow Resa to change the proxy settings.\""
	out, err := exec.Command("/usr/bin/osascript", "-e", script).CombinedOutput()
	if err != nil {
		if strings.Contains(string(out), "(-128)") {
			return errors.New("You canceled the change to the proxy settings.")
		}
		return fmt.Errorf("could not change proxy settings: %w: %s", err, strings.TrimSpace(string(out)))
	}
	return nil
}

// shellQuote wraps s in single quotes so that sh treats every character in it literally.
// An embedded single quote is closed, escaped, and reopened. Network service names come from
// networksetup and may contain anything, including $(...) and backticks, which would otherwise
// be expanded by the shell inside "do shell script" - as root, on the elevated path.
func shellQuote(s string) string {
	return "'" + strings.ReplaceAll(s, "'", `'\''`) + "'"
}

var appleScriptEscaper = strings.NewReplacer(`\`, `\\`, `"`, `\"`)

// appleScriptQuote wraps s in double quotes for AppleScript, where only \ and " are special.
// Go's %q is not a substitute: for non-printable runes it emits Go escapes (\u00XX, \a, \v)
// that AppleScript does not understand, which would corrupt the command.
func appleScriptQuote(s string) string {
	return `"` + appleScriptEscaper.Replace(s) + `"`
}
