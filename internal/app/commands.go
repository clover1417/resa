package app

import (
	"encoding/json"
	"errors"
	"fmt"
	"net/url"
	"os"
	"slices"
	"strings"

	"github.com/clover1417/resa/internal/autostart"
	"github.com/clover1417/resa/internal/config"
	"github.com/clover1417/resa/internal/logger"
)

var ErrMethod = errors.New("method not found")
var ErrParams = errors.New("invalid parameters")

type params struct {
	Value     json.RawMessage `json:"value"`
	URL       string          `json:"url"`
	Enabled   *bool           `json:"enabled"`
	Trusted   *bool           `json:"trusted"`
	Path      string          `json:"path"`
	Languages []string        `json:"languages"`
}

func (a *App) Call(method string, raw json.RawMessage) (any, error) {
	var p params
	if len(raw) > 0 && json.Unmarshal(raw, &p) != nil {
		return nil, ErrParams
	}
	c := a.config
	auto := autostart.Manager{}
	switch method {
	case "Status":
		return a.Status(), nil
	case "GetRecentActivity":
		return a.activity.latest(30), nil
	case "GetActivity":
		return a.activity.snapshot(), nil
	case "GetConfig":
		enabled, err := auto.IsEnabled()
		if err != nil {
			return nil, err
		}
		return map[string]any{
			"firstLaunch":         c.GetFirstLaunch(),
			"locale":              c.GetLocale(),
			"theme":               c.GetTheme(),
			"version":             config.Version,
			"autostart":           enabled,
			"lists":               c.GetFilterLists(),
			"regional":            c.GetFilterListsByLocales(p.Languages),
			"rules":               c.GetRules(),
			"dns":                 c.GetDNS(),
			"routing":             c.GetRouting(),
			"ignoredHosts":        c.GetIgnoredHosts(),
			"port":                c.GetPort(),
			"pacPort":             c.GetPACPort(),
			"caInstalled":         c.GetCAInstalled(),
			"keyStorage":          c.GetKeyStorage(),
			"hardwareUnavailable": a.HardwareKeyUnavailableReason(),
		}, nil
	case "StopProxy":
		return nil, a.StopProxy()
	case "Quit":
		return nil, a.Shutdown()
	case "ExportDebugData":
		return c.ExportDebugData()
	case "OpenLogsDirectory":
		return nil, logger.OpenLogsDirectory()
	case "ExportCustomFilterLists":
		return nil, a.exportLists(p.Path)
	}

	a.edits.Lock()
	defer a.edits.Unlock()
	if a.closing.Load() {
		return nil, errors.New("core shutting down")
	}
	var err error
	reload := false
	switch method {
	case "FinishIntro":
		c.FinishIntro()
	case "SetLocale":
		err = set(p.Value, c.SetLocale)
	case "SetTheme":
		err = set(p.Value, c.SetTheme)
	case "SetAutostart":
		err = set(p.Value, func(on bool) error {
			if on {
				return auto.Enable()
			}
			return auto.Disable()
		})
	case "SetRules":
		err = set(p.Value, c.SetRules)
		reload = true
	case "AllowDomain":
		u, e := url.Parse(p.URL)
		if e != nil || (u.Scheme != "http" && u.Scheme != "https") || u.Hostname() == "" || strings.ContainsAny(u.Hostname(), "|$^*#@/\n\r") {
			return nil, ErrParams
		}
		rule := "@@||" + strings.ToLower(u.Hostname()) + "^"
		rules := c.GetRules()
		if slices.Contains(rules, rule) {
			return nil, nil
		}
		err = c.SetRules(append(rules, rule))
		reload = true
	case "ToggleFilterList":
		if p.Enabled == nil || p.URL == "" {
			return nil, ErrParams
		}
		err = c.ToggleFilterList(p.URL, *p.Enabled)
		reload = true
	case "SetFilterListTrust":
		if p.Trusted == nil || p.URL == "" {
			return nil, ErrParams
		}
		err = c.SetFilterListTrust(p.URL, *p.Trusted)
		reload = true
	case "RemoveFilterList":
		if p.URL == "" {
			return nil, ErrParams
		}
		err = c.RemoveFilterList(p.URL)
		reload = true
	case "AddFilterList":
		err = set(p.Value, func(l config.FilterList) error {
			if err := customList(&l); err != nil {
				return err
			}
			l.Enabled = true
			return c.AddFilterList(l)
		})
		reload = true
	case "ImportCustomFilterLists":
		err = a.importLists(p.Path)
		reload = true
	case "UninstallCA":
		err = a.UninstallCA()
	case "SetCAKeyStorage":
		err = set(p.Value, a.SetCAKeyStorage)
	case "SetRouting", "SetDNSServer", "SetDNSCustomURL", "SetDNSSystemDomains":
		a.proxyMu.Lock()
		defer a.proxyMu.Unlock()
		switch method {
		case "SetRouting":
			err = set(p.Value, func(r config.RoutingConfig) error {
				if r.Mode != config.RoutingModeBlocklist && r.Mode != config.RoutingModeAllowlist {
					return ErrParams
				}
				return c.SetRouting(r)
			})
		case "SetDNSServer":
			err = set(p.Value, c.SetDNSServer)
		case "SetDNSCustomURL":
			err = set(p.Value, c.SetDNSCustomURL)
		case "SetDNSSystemDomains":
			err = set(p.Value, c.SetDNSSystemDomains)
		}
		if err == nil && a.proxy != nil {
			if method == "SetRouting" {
				a.refreshRouting()
			} else {
				a.refreshResolver()
			}
		}
	default:
		if !a.proxyMu.TryLock() {
			return nil, errors.New("proxy busy")
		}
		defer a.proxyMu.Unlock()
		if a.proxy != nil {
			return nil, errors.New("stop the proxy to change this setting")
		}
		switch method {
		case "SetPort":
			err = set(p.Value, c.SetPort)
		case "SetPACPort":
			err = set(p.Value, c.SetPACPort)
		case "SetIgnoredHosts":
			err = set(p.Value, c.SetIgnoredHosts)
		default:
			return nil, ErrMethod
		}
	}
	if err != nil {
		return nil, err
	}
	if reload {
		a.reload()
	}
	a.notify("config")
	return nil, nil
}

func set[T any](raw json.RawMessage, fn func(T) error) error {
	var value T
	if string(raw) == "null" || json.Unmarshal(raw, &value) != nil {
		return ErrParams
	}
	return fn(value)
}

func customList(l *config.FilterList) error {
	u, err := url.Parse(l.URL)
	if err != nil || u.Hostname() == "" || (u.Scheme != "http" && u.Scheme != "https") {
		return errors.New("enter an HTTP or HTTPS list URL")
	}
	if l.Trusted && u.Scheme != "https" {
		return errors.New("trusted lists require HTTPS")
	}
	l.Type = config.FilterListTypeCustom
	if l.Name == "" {
		l.Name = l.URL
	}
	return nil
}

func (a *App) importLists(path string) error {
	b, err := os.ReadFile(path)
	if err != nil {
		return fmt.Errorf("read lists: %w", err)
	}
	var entries []struct {
		config.FilterList
		Enabled *bool `json:"enabled"`
	}
	if json.Unmarshal(b, &entries) != nil || len(entries) == 0 {
		return errors.New("expected a nonempty array of filter lists")
	}
	lists := make([]config.FilterList, len(entries))
	for i, entry := range entries {
		lists[i] = entry.FilterList
		lists[i].Enabled = entry.Enabled == nil || *entry.Enabled
		lists[i].Trusted = false
		if err := customList(&lists[i]); err != nil {
			return err
		}
	}
	return a.config.AddFilterLists(lists)
}

func (a *App) exportLists(path string) error {
	lists := a.config.GetTargetTypeFilterLists(config.FilterListTypeCustom)
	if len(lists) == 0 {
		return errors.New("no custom filter lists to export")
	}
	data, err := json.MarshalIndent(lists, "", "  ")
	if err != nil {
		return fmt.Errorf("encode lists: %w", err)
	}
	if err := os.WriteFile(path, data, 0600); err != nil {
		return fmt.Errorf("export lists: %w", err)
	}
	return nil
}
