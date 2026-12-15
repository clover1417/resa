package proxy

import (
	"bytes"
	"context"
	"crypto/tls"
	"crypto/x509"
	"errors"
	"io"
	"net"
	"os"
	"testing"
	"time"
)

func TestSilentHandshakeRecovers(t *testing.T) {
	t.Parallel()
	srv, hellos := startHelloRecordingServer(t)
	cfg := &tls.Config{ServerName: "example.com", RootCAs: certPoolOf(srv), NextProtos: []string{"h2", "http/1.1"}}
	d := mirroringDialerFor(t, srv, goClientHello(t, cfg))
	dial := d.dialContext
	attempts := 0
	d.dialContext = func(ctx context.Context, network, addr string) (net.Conn, error) {
		attempts++
		if attempts == 1 {
			client, peer := net.Pipe()
			t.Cleanup(func() { peer.Close() })
			go io.Copy(io.Discard, peer)
			return client, nil
		}
		return dial(ctx, network, addr)
	}
	ctx, cancel := context.WithTimeout(t.Context(), backstopTimeout)
	defer cancel()
	conn, err := d.DialTLSContext(ctx, "tcp", "example.com:443")
	if err != nil {
		t.Fatal(err)
	}
	defer conn.Close()
	if attempts != 2 || len(hellos()) != 1 || d.useGoHello.Load() {
		t.Fatalf("dials = %d, completed hellos = %d, Go fallback = %t, want 2, 1, false", attempts, len(hellos()), d.useGoHello.Load())
	}
	state := conn.(uconn).ConnectionState()
	if state.NegotiatedProtocol != "h2" || state.ServerName != "example.com" || len(state.VerifiedChains) == 0 {
		t.Fatalf("handshake = %q, %q, %d chains, want h2 with a verified example.com certificate", state.NegotiatedProtocol, state.ServerName, len(state.VerifiedChains))
	}
}

func TestRetryStillVerifiesHostname(t *testing.T) {
	t.Parallel()
	srv, _ := startHelloRecordingServer(t)
	attempts := 0
	dial := func(ctx context.Context, network, addr string) (net.Conn, error) {
		attempts++
		if attempts == 1 {
			return &replyConn{err: os.ErrDeadlineExceeded}, nil
		}
		return (&net.Dialer{}).DialContext(ctx, network, srv.Listener.Addr().String())
	}
	conn, err := dialStandardTLS(t.Context(), "tcp", "invalid.example:443", dial, &tls.Config{ServerName: "invalid.example", RootCAs: certPoolOf(srv)})
	if err == nil {
		conn.Close()
		t.Fatal("accepted a mismatched certificate")
	}
	var mismatch x509.HostnameError
	if !errors.As(err, &mismatch) || attempts != 2 {
		t.Fatalf("dials = %d, err = %v, want 2 and a hostname error", attempts, err)
	}
}

func TestHandshakeRetryRequiresSilence(t *testing.T) {
	t.Parallel()
	tests := []struct {
		name      string
		reply     []byte
		err       error
		wantDials int
	}{
		{"timeout", nil, os.ErrDeadlineExceeded, 2},
		{"partial record", []byte{22}, os.ErrDeadlineExceeded, 1},
		{"closed", nil, io.EOF, 1},
		{"alert", []byte{21, 3, 3, 0, 2, 2, 40}, io.EOF, 1},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			t.Parallel()
			attempts := 0
			dial := func(context.Context, string, string) (net.Conn, error) {
				attempts++
				return &replyConn{reply: tt.reply, err: tt.err}, nil
			}
			conn, err := dialStandardTLS(t.Context(), "tcp", "example.com:443", dial, &tls.Config{ServerName: "example.com"})
			if err == nil {
				conn.Close()
				t.Fatal("handshake succeeded with no valid reply")
			}
			if attempts != tt.wantDials {
				t.Fatalf("dials = %d, want %d", attempts, tt.wantDials)
			}
		})
	}
}

func TestHelloRecordsPreserveBytes(t *testing.T) {
	t.Parallel()
	hello := goClientHello(t, &tls.Config{ServerName: "example.com"})
	original := bytes.Clone(hello)
	raw := &replyConn{}
	c := &helloRecordConn{Conn: raw}
	for range 2 {
		n, err := c.Write(hello)
		if err != nil || n != len(hello) {
			t.Fatalf("write = %d, %v, want %d, nil", n, err, len(hello))
		}
	}
	header, err := readClientHello(&raw.out)
	if err != nil {
		t.Fatal(err)
	}
	body, err := readClientHello(&raw.out)
	if err != nil {
		t.Fatal(err)
	}
	if len(header) != recordHeaderLen+4 || !bytes.Equal(header[:3], original[:3]) || !bytes.Equal(body[:3], original[:3]) || !bytes.Equal(bytes.Join([][]byte{header[5:], body[5:]}, nil), original[5:]) {
		t.Fatal("reassembled handshake differs from original")
	}
	if !bytes.Equal(hello, original) || !bytes.Equal(raw.out.Bytes(), original) {
		t.Fatal("modified input or later write")
	}
}

type replyConn struct {
	net.Conn
	out   bytes.Buffer
	reply []byte
	err   error
}

func (c *replyConn) Write(p []byte) (int, error) { return c.out.Write(p) }
func (c *replyConn) Read(p []byte) (int, error) {
	if len(c.reply) == 0 {
		return 0, c.err
	}
	n := copy(p, c.reply)
	c.reply = c.reply[n:]
	return n, nil
}
func (*replyConn) SetReadDeadline(time.Time) error { return nil }
func (*replyConn) Close() error                    { return nil }
