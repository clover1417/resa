package process

import (
	"context"
	"errors"
	"fmt"
	"log"
	"net"
	"net/http"
	"strconv"
	"sync"
)

// FindByRequest returns process information for the owner of r's TCP/IPv4
// source port. On macOS, if the owner is a system service working for an app,
// it returns the app, with the owner in [Info.Via].
//
// Only works for local requests. Returns [ErrNotFound] if no process owns the
// port.
//
// The request context must contain [http.LocalAddrContextKey], which is set for
// requests handled by an [http.Server].
func FindByRequest(r *http.Request) (Info, error) {
	srcHost, srcPortStr, err := net.SplitHostPort(r.RemoteAddr)
	if err != nil {
		return Info{}, fmt.Errorf("parse RemoteAddr: %w", err)
	}
	srcPort, err := strconv.ParseUint(srcPortStr, 10, 16)
	if err != nil {
		return Info{}, fmt.Errorf("parse source port: %w", err)
	}
	srcIP := net.ParseIP(srcHost)
	if srcIP == nil {
		return Info{}, fmt.Errorf("invalid source IP: %s", srcHost)
	}
	localAddr, ok := r.Context().Value(http.LocalAddrContextKey).(net.Addr)
	if !ok {
		return Info{}, fmt.Errorf("failed to retrieve local server address from request context")
	}
	dstHost, dstPortStr, err := net.SplitHostPort(localAddr.String())
	if err != nil {
		return Info{}, fmt.Errorf("parse local address: %w", err)
	}
	dstPort, err := strconv.ParseUint(dstPortStr, 10, 16)
	if err != nil {
		return Info{}, fmt.Errorf("parse destination port: %w", err)
	}
	dstIP := net.ParseIP(dstHost)
	if dstIP == nil {
		return Info{}, fmt.Errorf("invalid destination IP: %s", dstHost)
	}

	return FindConnection(uint16(srcPort), uint16(dstPort), srcIP, dstIP)
}

func FindConnection(srcPort, dstPort uint16, srcIP, dstIP net.IP) (Info, error) {
	pid, err := findPIDByIP(srcPort, dstPort, srcIP, dstIP)
	if err != nil {
		return Info{}, fmt.Errorf("find pid by IP parameters: %w", err)
	}
	path, err := pidExecutablePath(pid)
	if err != nil {
		return Info{PID: pid}, fmt.Errorf("find executable path for pid %d: %w", pid, err)
	}

	return appOf(Info{PID: pid, ExecutablePath: path}), nil
}

type ownerKey struct{}

type owner struct {
	once sync.Once
	info Info
}

func ConnContext(ctx context.Context, _ net.Conn) context.Context {
	return context.WithValue(ctx, ownerKey{}, new(owner))
}

// RequestOwner resolves the local socket once, off the accept loop. A peer
// may already have closed its fd, or its /proc entries may be inaccessible.
func RequestOwner(r *http.Request) Info {
	return requestOwner(r, FindByRequest, log.Printf)
}

func requestOwner(r *http.Request, find func(*http.Request) (Info, error), report func(string, ...any)) Info {
	o, _ := r.Context().Value(ownerKey{}).(*owner)
	if o == nil {
		o = new(owner)
	}
	o.once.Do(func() {
		var err error
		o.info, err = find(r)
		if err != nil && !errors.Is(err, ErrNotFound) {
			report("resolve request owner: %v", err)
		}
	})
	return o.info
}
