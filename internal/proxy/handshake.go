package proxy

import (
	"context"
	"crypto/tls"
	"encoding/binary"
	"errors"
	"io"
	"net"
	"os"
	"time"
)

type dialContextFunc func(context.Context, string, string) (net.Conn, error)
type handshakeFunc func(context.Context, net.Conn) (net.Conn, error)

func dialStandardTLS(ctx context.Context, network, addr string, dial dialContextFunc, config *tls.Config) (net.Conn, error) {
	return dialUpstreamTLS(ctx, network, addr, dial, func(ctx context.Context, raw net.Conn) (net.Conn, error) {
		conn := tls.Client(raw, config)
		if err := conn.HandshakeContext(ctx); err != nil {
			return nil, err
		}
		return conn, nil
	})
}

// Some paths establish TCP but never acknowledge the first TLS record.
// Only retry a silent first read. An alert, certificate error, or even a
// partial reply rules this out. The HTTP request hasn't been sent yet.
func dialUpstreamTLS(ctx context.Context, network, addr string, dial dialContextFunc, handshake handshakeFunc) (net.Conn, error) {
	raw, err := dial(ctx, network, addr)
	if err != nil {
		return nil, err
	}

	// http.Transport doesn't time custom TLS handshakes. Both attempts,
	// including the second TCP dial, share the same handshake budget.
	ctx, cancel := context.WithTimeout(ctx, tlsHandshakeTimeout)
	defer cancel()
	first := &firstReplyConn{Conn: raw}
	conn, err := handshake(ctx, first)
	if err == nil {
		return conn, nil
	}
	raw.Close()
	if ctx.Err() != nil {
		return nil, ctx.Err()
	}
	if !first.silent {
		return nil, err
	}

	raw, err = dial(ctx, network, addr)
	if err != nil {
		return nil, err
	}
	conn, err = handshake(ctx, &helloRecordConn{Conn: raw})
	if err != nil {
		raw.Close()
		if ctx.Err() != nil {
			return nil, ctx.Err()
		}
		return nil, err
	}
	return conn, nil
}

type firstReplyConn struct {
	net.Conn
	read, silent bool
}

func (c *firstReplyConn) Read(p []byte) (int, error) {
	if c.read {
		return c.Conn.Read(p)
	}
	c.read = true
	if err := c.SetReadDeadline(time.Now().Add(1500 * time.Millisecond)); err != nil {
		return c.Conn.Read(p)
	}
	n, err := c.Conn.Read(p)
	c.silent = n == 0 && errors.Is(err, os.ErrDeadlineExceeded)
	if clearErr := c.SetReadDeadline(time.Time{}); err == nil {
		err = clearErr
	}
	return n, err
}

type helloRecordConn struct {
	net.Conn
	wrote bool
}

// Send the handshake header and body in adjacent TLS records (RFC 8446,
// section 5.1). Neither the ClientHello bytes nor later records change.
func (c *helloRecordConn) Write(p []byte) (int, error) {
	if c.wrote {
		return c.Conn.Write(p)
	}
	c.wrote = true
	const handshakeHeaderLen = 4
	const boundary = recordHeaderLen + handshakeHeaderLen
	if len(p) <= boundary || p[0] != recordTypeHandshake || p[5] != 1 ||
		int(binary.BigEndian.Uint16(p[3:5])) != len(p)-recordHeaderLen {
		return c.Conn.Write(p)
	}

	b := make([]byte, len(p)+recordHeaderLen)
	copy(b, p[:boundary])
	binary.BigEndian.PutUint16(b[3:5], handshakeHeaderLen)
	copy(b[boundary:], p[:3])
	binary.BigEndian.PutUint16(b[boundary+3:], uint16(len(p)-boundary))
	copy(b[boundary+recordHeaderLen:], p[boundary:])
	n, err := c.Conn.Write(b)
	if n != len(b) && err == nil {
		err = io.ErrShortWrite
	}
	return min(n, boundary) + max(0, n-boundary-recordHeaderLen), err
}
