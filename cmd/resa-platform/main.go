//go:build windows || darwin

// Native operations for resa-core. The parent creates both pipes; there is no listening address.
package main

import (
	"crypto/x509"
	"encoding/json"
	"errors"
	"fmt"
	"net"
	"os"
	"os/signal"
	"path/filepath"
	"sync/atomic"
	"syscall"

	"github.com/clover1417/resa/internal/autostart"
	"github.com/clover1417/resa/internal/certgen"
	"github.com/clover1417/resa/internal/certstore"
	"github.com/clover1417/resa/internal/config"
	"github.com/clover1417/resa/internal/constants"
	"github.com/clover1417/resa/internal/hwkey"
	"github.com/clover1417/resa/internal/netmon"
	"github.com/clover1417/resa/internal/process"
	"github.com/clover1417/resa/internal/sysproxy"
)

type service struct {
	pac        string
	store      *certstore.DiskCertStore
	issuer     *certgen.CertGenerator
	network    atomic.Value
	generation atomic.Uint64
}
type manager struct {
	Installed bool                  `json:"caInstalled"`
	Storage   config.KeyStorageType `json:"keyStorage"`
}

func (m *manager) GetCAInstalled() bool                 { return m.Installed }
func (m *manager) SetCAInstalled(installed bool)        { m.Installed = installed }
func (m *manager) GetKeyStorage() config.KeyStorageType { return m.Storage }

func (s *service) closeCA() {
	if s.store != nil {
		s.store.Close()
	}
	s.store = nil
	s.issuer = nil
}
func (s *service) call(method string, raw json.RawMessage) (any, error) {
	var login autostart.Manager
	switch method {
	case "hardware":
		return nil, hwkey.Available()
	case "login":
		if string(raw) == "null" {
			return login.IsEnabled()
		}
		if string(raw) == "true" {
			return nil, login.Enable()
		}
		return nil, login.Disable()
	case "network":
		state := s.network.Load().(netmon.State)
		return map[string]any{"Domains": state.Domains, "VPNHandlesAllDNS": state.VPNHandlesAllDNS, "generation": s.generation.Load()}, nil
	case "owner":
		var ports [2]uint16
		if err := json.Unmarshal(raw, &ports); err != nil {
			return nil, err
		}
		info, _ := process.FindConnection(ports[0], ports[1], net.IPv4(127, 0, 0, 1), net.IPv4(127, 0, 0, 1))
		name, _ := info.Name()
		return map[string]any{"id": info.PID, "name": name, "diskPath": info.ExecutablePath}, nil
	case "restore", "preflight":
		if err := sysproxy.Restore(s.pac); err != nil {
			return nil, err
		}
		s.pac = ""
		return true, nil
	case "apply":
		var url string
		if err := json.Unmarshal(raw, &url); err != nil {
			return nil, err
		}
		if err := sysproxy.Apply(url); err != nil {
			return nil, err
		}
		s.pac = url
		return nil, nil
	case "init", "remove":
		var m manager
		if err := json.Unmarshal(raw, &m); err != nil {
			return nil, err
		}
		if m.Storage != config.KeyStorageHardware && m.Storage != config.KeyStorageDisk {
			return nil, errors.New("unknown CA key storage")
		}
		s.closeCA()
		store, err := certstore.NewDiskCertStore(&m, config.DataDir, constants.OrgName)
		if err != nil {
			return nil, err
		}
		s.store = store
		if method == "remove" {
			if !m.Installed {
				if _, err := os.Stat(filepath.Join(config.DataDir, "Certs", "rootCA.pem")); errors.Is(err, os.ErrNotExist) {
					return nil, nil
				} else if err != nil {
					return nil, err
				}
				m.Installed = true
			}
			return nil, store.UninstallCA()
		}
		if err := store.Init(); err != nil {
			return nil, err
		}
		s.issuer, err = certgen.NewCertGenerator(store, constants.OrgName)
		return nil, err
	case "trusted":
		if s.store == nil {
			return false, nil
		}
		ca, err := s.store.GetCA()
		if err != nil {
			return nil, err
		}
		_, err = ca.Cert.Verify(x509.VerifyOptions{})
		return err == nil, nil
	case "leaf":
		if s.issuer == nil {
			return nil, errors.New("certificate store closed")
		}
		var host string
		if err := json.Unmarshal(raw, &host); err != nil {
			return nil, err
		}
		cert, err := s.issuer.GetCertificate(host)
		if err != nil {
			return nil, err
		}
		key, err := x509.MarshalPKCS8PrivateKey(cert.PrivateKey)
		if err != nil {
			return nil, err
		}
		return map[string]any{"chain": cert.Certificate, "key": key}, nil
	}
	return nil, fmt.Errorf("unknown method: %s", method)
}

type request struct {
	Method string
	Value  json.RawMessage
}

func main() {
	// A broken reply pipe must not bypass the deferred proxy restore.
	signal.Ignore(syscall.SIGPIPE)
	var s service
	defer s.closeCA()
	defer func() {
		if s.pac != "" {
			if err := sysproxy.Restore(s.pac); err != nil {
				fmt.Fprintln(os.Stderr, err)
			}
		}
	}()
	in, out := json.NewDecoder(os.Stdin), json.NewEncoder(os.Stdout)
	// Keep reading during a password prompt. Only the proxy owner needs to
	// finish its work after the core disappears.
	requests := make(chan request)
	var busy atomic.Bool
	go func() {
		defer close(requests)
		for {
			var req request
			if in.Decode(&req) != nil {
				if busy.Load() {
					abort()
				}
				return
			}
			busy.Store(req.Method != "apply" && req.Method != "restore" && req.Method != "preflight")
			requests <- req
		}
	}()
	var monitor *netmon.Monitor
	for req := range requests {
		if req.Method == "network" && monitor == nil {
			monitor = netmon.New(func(state netmon.State) { s.network.Store(state) }, func() { s.generation.Add(1) })
			defer monitor.Close()
		}
		result, err := s.call(req.Method, req.Value)
		busy.Store(false)
		reply := map[string]any{"result": result}
		if err != nil {
			reply = map[string]any{"error": err.Error()}
		}
		if out.Encode(reply) != nil {
			return
		}
	}
}
