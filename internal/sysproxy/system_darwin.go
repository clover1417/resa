package sysproxy

/*
#cgo LDFLAGS: -framework SystemConfiguration -framework Security -framework CoreFoundation
#include <SystemConfiguration/SystemConfiguration.h>
#include <Security/Authorization.h>
#include <stdlib.h>

typedef struct {
    AuthorizationRef auth;
    SCPreferencesRef prefs;
    CFMutableDictionaryRef services;
    int locked;
} session;

static void finish(session *s) {
    if(s->services) CFRelease(s->services);
    if(s->locked) SCPreferencesUnlock(s->prefs);
    if(s->prefs) CFRelease(s->prefs);
    if(s->auth) AuthorizationFree(s->auth, kAuthorizationFlagDefaults);
    free(s);
}

static session *begin(void) {
    session *s=calloc(1,sizeof(session));
    if (!s) return NULL;
    if (AuthorizationCreate(NULL,kAuthorizationEmptyEnvironment,kAuthorizationFlagDefaults,&s->auth)!=errAuthorizationSuccess) goto fail;
    s->prefs=SCPreferencesCreateWithAuthorization(NULL,CFSTR("Resa"),NULL,s->auth);
    if (!s->prefs || !SCPreferencesLock(s->prefs,true)) goto fail;
    s->locked=1;
    CFDictionaryRef all=SCPreferencesGetValue(s->prefs,CFSTR("NetworkServices"));
    if (!all || CFGetTypeID(all)!=CFDictionaryGetTypeID()) goto fail;
    s->services=(CFMutableDictionaryRef)CFPropertyListCreateDeepCopy(NULL,all,kCFPropertyListMutableContainers);
    if (s->services) return s;
fail:
    finish(s);
    return NULL;
}

static void *readServices(session *s, int *size) {
    CFDataRef d=CFPropertyListCreateData(NULL,s->services,kCFPropertyListBinaryFormat_v1_0,0,NULL);
    if (!d) return NULL;
    *size=(int)CFDataGetLength(d);
    void *buf=malloc(*size);
    if (buf) CFDataGetBytes(d,CFRangeMake(0,*size),buf);
    CFRelease(d);
    return buf;
}

// Merge only Proxies. Never rewrite any other network preferences from the journal.
static int writeService(session *s, const char *id, void *bytes, int length) {
    CFStringRef key=CFStringCreateWithCString(NULL,id,kCFStringEncodingUTF8);
    if (!key) return 0;
    CFMutableDictionaryRef service=(CFMutableDictionaryRef)CFDictionaryGetValue(s->services,key);
    CFRelease(key);
    if (!service) return 0;
    CFDataRef data=CFDataCreate(NULL,bytes,length);
    if (!data) return 0;
    CFPropertyListRef proxies=CFPropertyListCreateWithData(NULL,data,0,NULL,NULL);
    CFRelease(data);
    if (!proxies) return 0;
    CFDictionarySetValue(service,CFSTR("Proxies"),proxies);
    CFRelease(proxies);
    return 1;
}

static int commit(session *s) {
    return SCPreferencesSetValue(s->prefs,CFSTR("NetworkServices"),s->services) &&
        SCPreferencesCommitChanges(s->prefs) && SCPreferencesApplyChanges(s->prefs);
}
*/
import "C"

import (
	_ "embed"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"unsafe"

	"github.com/clover1417/resa/internal/config"
	"howett.net/plist"
)

//go:embed exclusions/darwin.txt
var platformSpecificExcludedHosts []byte

type journal struct {
	URL      string
	Services map[string]map[string]any
}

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
	if err := Recover(true); err != nil {
		return err
	}
	return update(&journal{URL: url, Services: make(map[string]map[string]any)}, true)
}

func Recover(_ bool) error { return clearOwned("") }

func clearOwned(url string) error {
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
	if !strings.HasPrefix(j.URL, "http://127.0.0.1:") || !strings.Contains(j.URL, "/proxy.pac?v=") {
		return errors.New("invalid proxy recovery file")
	}
	if err := update(&j, false); err != nil {
		return err
	}
	return os.Remove(journalPath())
}

func update(j *journal, install bool) error {
	s := C.begin()
	if s == nil {
		return errors.New("could not lock network settings; authorize Resa in System Settings")
	}
	defer C.finish(s)
	var length C.int
	data := C.readServices(s, &length)
	if data == nil {
		return errors.New("could not read network services")
	}
	defer C.free(data)
	var services map[string]struct{ Proxies map[string]any }
	if _, err := plist.Unmarshal(C.GoBytes(data, length), &services); err != nil {
		return err
	}
	for id, service := range services {
		p := service.Proxies
		if p == nil {
			continue
		}
		if install {
			if other, ok := p["ProxyAutoConfigURLString"].(string); ok && strings.HasPrefix(other, "http://127.0.0.1:") && strings.Contains(other, "/proxy.pac?v=") && fmt.Sprint(p["ProxyAutoConfigEnable"]) == "1" {
				return errors.New("another Resa proxy is configured")
			}
			j.Services[id] = enablePAC(p, j.URL)
		} else if !restorePAC(p, j.Services[id], j.URL) {
			continue
		}
		raw, err := plist.Marshal(p, plist.BinaryFormat)
		if err != nil {
			return err
		}
		key := C.CString(id)
		ok := C.writeService(s, key, unsafe.Pointer(&raw[0]), C.int(len(raw)))
		C.free(unsafe.Pointer(key))
		if ok == 0 {
			return fmt.Errorf("write proxy settings for %s", id)
		}
	}
	if install {
		if len(j.Services) == 0 {
			return errors.New("no network services with proxy settings")
		}
		if err := j.save(); err != nil {
			return err
		}
	}
	if C.commit(s) == 0 {
		return errors.New("could not apply network settings; Resa kept the recovery file")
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
