package app

import (
	"context"
	"errors"
	"fmt"
	"log"
	"net"
	"runtime/debug"
	"strings"
	"sync"
	"sync/atomic"
	"time"

	"github.com/irbis-sh/zen-desktop/internal/certgen"
	"github.com/irbis-sh/zen-desktop/internal/certstore"
	"github.com/irbis-sh/zen-desktop/internal/config"
	"github.com/irbis-sh/zen-desktop/internal/constants"
	"github.com/irbis-sh/zen-desktop/internal/dns/doh"
	"github.com/irbis-sh/zen-desktop/internal/dns/resolver"
	"github.com/irbis-sh/zen-desktop/internal/filter/whitelistserver"
	"github.com/irbis-sh/zen-desktop/internal/filterliststore"
	"github.com/irbis-sh/zen-desktop/internal/hwkey"
	"github.com/irbis-sh/zen-desktop/internal/netmon"
	"github.com/irbis-sh/zen-desktop/internal/proxy"
	"github.com/irbis-sh/zen-desktop/internal/redacted"
	"github.com/irbis-sh/zen-desktop/internal/routing"
	"github.com/irbis-sh/zen-desktop/internal/sysproxy"
)

type App struct {
	config             *config.Config
	certStore          *certstore.DiskCertStore
	systemProxyManager *sysproxy.Manager
	filterListStore    *filterliststore.FilterListStore
	proxyMu            sync.Mutex
	proxy              *proxy.Proxy
	live               *liveFilter
	whitelistSrv       *whitelistserver.Server
	resolver           *resolver.Resolver
	netMonitor         *netmon.Monitor
	stopping           atomic.Int32
	closing            atomic.Bool
	buildAbortMu       sync.Mutex
	buildAbort         context.CancelCauseFunc
	revision           atomic.Uint64
	edits              sync.Mutex

	activity activity
	stateMu  sync.Mutex
	state    Status
	notify   func(string)
}

type Status struct {
	State   string          `json:"state"`
	Error   string          `json:"error"`
	Warning string          `json:"warning"`
	Port    int             `json:"activePort"`
	PAC     string          `json:"pac"`
	Seen    uint64          `json:"seen"`
	Blocked uint64          `json:"blocked"`
	Builds  int             `json:"builds"`
	DNS     resolver.Status `json:"dnsStatus"`
}

func NewApp(appConfig *config.Config, notify func(string)) (*App, error) {
	certStore, err := certstore.NewDiskCertStore(appConfig, config.DataDir, constants.OrgName)
	if err != nil {
		return nil, fmt.Errorf("create cert store: %w", err)
	}

	cacheDir, err := config.GetCacheDir()
	if err != nil {
		return nil, fmt.Errorf("get cache dir: %w", err)
	}
	filterListStore, err := filterliststore.New(cacheDir)
	if err != nil {
		return nil, fmt.Errorf("create filter list store: %w", err)
	}

	a := &App{
		config:             appConfig,
		certStore:          certStore,
		systemProxyManager: sysproxy.NewManager(appConfig.GetPACPort()),
		filterListStore:    filterListStore,
		notify:             notify,
		state:              Status{State: "off"},
	}
	a.activity.changed = func() { notify("activity") }
	return a, nil
}

func (a *App) Status() Status {
	a.stateMu.Lock()
	s := a.state
	a.stateMu.Unlock()
	a.activity.mu.Lock()
	s.Seen, s.Blocked = a.activity.seen, a.activity.blocked
	a.activity.mu.Unlock()
	return s
}

func (a *App) update(fn func(*Status)) {
	a.stateMu.Lock()
	fn(&a.state)
	a.stateMu.Unlock()
	a.notify("status")
}

// StartProxy reserves the transition before returning to the socket reader.
// A subsequent StopProxy can then cancel even a build that has yet to run.
func (a *App) StartProxy() <-chan error {
	done := make(chan error, 1)
	if !a.proxyMu.TryLock() {
		done <- errors.New("proxy busy")
		return done
	}
	if a.proxy != nil || a.stopping.Load() > 0 || a.closing.Load() {
		a.proxyMu.Unlock()
		done <- nil
		return done
	}
	a.update(func(s *Status) { *s = Status{State: "starting"} })
	go func() {
		err := a.startProxy()
		a.proxyMu.Unlock()
		if errors.Is(err, errBuildAborted) {
			err = nil
		}
		done <- err
	}()
	return done
}

func (a *App) startProxy() (err error) {
	defer func() {
		if err != nil {
			a.live = nil
			a.whitelistSrv = nil
			a.proxy = nil
			a.update(func(s *Status) {
				s.State = "off"
				if !errors.Is(err, errBuildAborted) {
					s.Error = err.Error()
				}
			})
		}
		a.notify("config")
	}()
	if err = sysproxy.Recover(true); err != nil {
		return err
	}
	a.live = &liveFilter{activity: &a.activity}
	a.whitelistSrv = whitelistserver.New(a.live)
	if err = a.buildAndPublish(); err != nil {
		return err
	}
	if a.stopping.Load() > 0 {
		return errBuildAborted
	}
	if err := a.whitelistSrv.Start(); err != nil {
		return fmt.Errorf("start whitelist server: %w", err)
	}
	defer func() {
		if err != nil {
			a.whitelistSrv.Stop()
		}
	}()

	trustCaveat := a.certStore.Init()
	if trustCaveat != nil {
		if !errors.Is(trustCaveat, certstore.ErrNoSystemTrustStore) {
			return fmt.Errorf("initialize cert store: %w", trustCaveat)
		}
		// The store initialized successfully, but the CA could only be installed
		// into NSS databases (e.g. on NixOS). Not fatal: warn once the proxy is up.
		log.Printf("cert store init: %v", trustCaveat)
	}

	// The generator picks its issuer from the loaded CA, so it must come after Init.
	certGenerator, err := certgen.NewCertGenerator(a.certStore, constants.OrgName)
	if err != nil {
		return fmt.Errorf("create cert generator: %w", err)
	}

	routingPolicy := routing.NewPolicy(a.config.GetRouting())

	a.resolver = a.newResolver(a.config.GetDNS())
	var netResolver *net.Resolver
	var cnames func(ctx context.Context, host string) []string
	if a.resolver != nil {
		// Before the proxy starts, so that the resolver has the network's domains for the
		// first request.
		a.netMonitor = newNetMonitor(a.resolver)
		defer func() {
			if err != nil {
				a.closeResolver()
			}
		}()
		netResolver = a.resolver.NetResolver()
		cnames = a.resolver.CNAMEs
	}

	a.proxy, err = proxy.NewProxy(a.live, certGenerator, a.config.GetPort(), routingPolicy.Route, constants.LocalEndpointHost, a.live, netResolver, cnames)
	if err != nil {
		return fmt.Errorf("create proxy: %w", err)
	}

	port, err := a.proxy.Start()
	if err != nil {
		return fmt.Errorf("start proxy: %w", err)
	}

	a.systemProxyManager.SetPACPort(a.config.GetPACPort())
	if err := sysproxy.Recover(true); err != nil {
		a.proxy.Stop()
		return err
	}
	setErr := a.systemProxyManager.Set(port, a.config.GetIgnoredHosts(), routingPolicy.Route)
	if setErr != nil && !errors.Is(setErr, sysproxy.ErrUnsupportedDesktopEnvironment) {
		return errors.Join(setErr, a.proxy.Stop())
	}
	a.update(func(s *Status) {
		s.State = "on"
		s.Port = port
		s.PAC = a.systemProxyManager.PACURL()
		if warning := errors.Join(trustCaveat, setErr); warning != nil {
			s.Warning = warning.Error()
		}
	})
	return nil
}

func (a *App) buildAndPublish() error {
	rev := a.revision.Load()
	g, err := a.buildFilter()
	if err != nil {
		return err
	}
	if a.proxy != nil && rev != a.revision.Load() {
		return errBuildAborted
	}
	a.live.publish(g)
	// The temporary maps and the superseded tree can otherwise stay
	// resident for the entire idle interval after a build.
	debug.FreeOSMemory()
	a.update(func(s *Status) {
		s.Error = ""
		s.Builds++
	})
	return nil
}

func (a *App) reload() {
	rev := a.revision.Add(1)
	if a.Status().State == "on" {
		a.abortBuild()
	}
	time.AfterFunc(300*time.Millisecond, func() {
		if a.revision.Load() != rev {
			return
		}
		a.proxyMu.Lock()
		defer a.proxyMu.Unlock()
		if a.proxy == nil || a.stopping.Load() > 0 || a.revision.Load() != rev {
			return
		}
		err := a.buildAndPublish()
		if err != nil && !errors.Is(err, errBuildAborted) {
			a.update(func(s *Status) { s.Error = err.Error() })
		}
	})
}

// newResolver returns the resolver dnsConfig selects, or nil for the OS resolver. It
// logs Server only once DoHServer has accepted it, which makes it one of the constants.
// It never logs CustomURL, which can hold an account ID, as NextDNS's do, nor an unknown
// Server, which may be a URL pasted into the wrong field.
func (a *App) newResolver(dnsConfig config.DNSConfig) *resolver.Resolver {
	url, bootstrap, ok := dnsConfig.DoHServer()
	switch {
	case ok:
		log.Printf("resolving upstream hosts through DoH server %s", dnsConfig.Server)
		return resolver.New(doh.NewClient(url, bootstrap), dnsConfig.SystemDomains, func(s resolver.Status) {
			if s.Mode == resolver.StatusFailing {
				// The error can hold a custom server's URL or host. A certificate error can
				// also name the network the user is on, since a login page's certificate
				// lists its domains. The settings page shows it as it is: unlike a log, it
				// isn't shared.
				log.Printf("DNS status: %s (%s)", s.Mode, redacted.Redacted(s.Error))
			} else {
				log.Printf("DNS status: %s", s.Mode)
			}
			a.setDNSStatus(s)
		})
	case dnsConfig.Server == config.DNSServerCustom:
		log.Println("custom DNS server has no URL, using the OS resolver")
	case dnsConfig.Server != "" && dnsConfig.Server != config.DNSServerSystem:
		log.Println("unknown DNS server in config, using the OS resolver")
	}
	return nil
}

// newNetMonitor returns a monitor that keeps r up to date with the network. Its callbacks
// take only r's lock, never proxyMu, which Close is called with.
func newNetMonitor(r *resolver.Resolver) *netmon.Monitor {
	return netmon.New(
		func(s netmon.State) {
			// The domains can name the network the user is on, such as an employer's.
			log.Printf("DNS routing: %d network domains (%s), VPN handles all DNS: %t",
				len(s.Domains), redacted.Redacted(strings.Join(s.Domains, " ")), s.VPNHandlesAllDNS)
			r.SetRouting(s.Domains, s.VPNHandlesAllDNS)
		},
		func() {
			log.Println("network changed")
			r.NetworkChanged()
		},
	)
}

// closeResolver closes the network monitor and then the resolver, so that no monitor
// callback reaches a closed resolver.
func (a *App) closeResolver() {
	a.netMonitor.Close()
	a.netMonitor = nil
	a.resolver.Close()
	a.resolver = nil
	// After Close, which ends the resolver's callbacks, so that the empty status is the
	// last one.
	a.setDNSStatus(resolver.Status{})
}

func (a *App) setDNSStatus(status resolver.Status) {
	a.update(func(s *Status) { s.DNS = status })
}

func (a *App) Shutdown() error {
	a.closing.Store(true)
	return a.StopProxy()
}

func (a *App) StopProxy() (err error) {
	a.stopping.Add(1)
	defer a.stopping.Add(-1)
	a.abortBuild()
	a.proxyMu.Lock()
	defer a.proxyMu.Unlock()
	if a.proxy == nil {
		return nil
	}
	a.update(func(s *Status) { s.State = "stopping" })
	clearErr := a.systemProxyManager.Clear()
	if errors.Is(clearErr, sysproxy.ErrUnsupportedDesktopEnvironment) {
		clearErr = nil
	}
	err = errors.Join(clearErr, a.proxy.Stop(), a.whitelistSrv.Stop())
	if a.resolver != nil {
		a.closeResolver()
	}
	a.proxy = nil
	a.whitelistSrv = nil
	a.live = nil
	a.revision.Add(1)
	a.update(func(s *Status) {
		s.State = "off"
		s.Port = 0
		s.PAC = ""
		s.Warning = ""
		if err != nil {
			s.Error = err.Error()
		}
	})
	debug.FreeOSMemory()
	return err
}

func (a *App) setBuildAbort(abort context.CancelCauseFunc) {
	a.buildAbortMu.Lock()
	defer a.buildAbortMu.Unlock()
	a.buildAbort = abort
}

func (a *App) abortBuild() {
	a.buildAbortMu.Lock()
	defer a.buildAbortMu.Unlock()
	if a.buildAbort != nil {
		a.buildAbort(errBuildAborted)
	}
}

func (a *App) UninstallCA() error {
	a.proxyMu.Lock()
	defer a.proxyMu.Unlock()
	if a.proxy != nil {
		return errors.New("stop the proxy to uninstall the CA")
	}
	return a.certStore.UninstallCA()
}

// SetCAKeyStorage switches where the CA's private key is stored. A key cannot move between disk
// and hardware, so this uninstalls the current CA, and the next proxy start creates a new one.
func (a *App) SetCAKeyStorage(storage config.KeyStorageType) (err error) {
	defer func() {
		if err != nil {
			log.Printf("failed to set CA key storage: %v", err)
		}
	}()

	if storage != config.KeyStorageDisk && storage != config.KeyStorageHardware {
		return fmt.Errorf("unknown key storage %q", storage)
	}

	// Holding proxyMu keeps a proxy start from loading the old CA halfway through the switch.
	a.proxyMu.Lock()
	defer a.proxyMu.Unlock()
	if a.proxy != nil {
		return errors.New("stop the proxy to change CA key storage")
	}

	if storage == a.config.GetKeyStorage() {
		return nil
	}
	if storage == config.KeyStorageHardware {
		if err := hwkey.Available(); err != nil {
			return fmt.Errorf("hardware key unavailable: %w", err)
		}
	}
	if a.config.GetCAInstalled() {
		if err := a.certStore.UninstallCA(); err != nil {
			return fmt.Errorf("uninstall CA: %w", err)
		}
	} else if err := a.certStore.DiscardKey(); err != nil {
		// Not fatal: the next CA creation replaces the key anyway, and failing here would stop
		// the user from switching back to disk when the hardware is what broke.
		log.Printf("discard CA key: %v", err)
	}
	if err := a.config.SetKeyStorage(storage); err != nil {
		return err
	}

	log.Printf("CA key storage set to %s", storage)
	return nil
}

func (a *App) HardwareKeyUnavailableReason() string {
	if err := hwkey.Available(); err != nil {
		return err.Error()
	}
	return ""
}
