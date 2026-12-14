package process

import (
	"errors"
	"net"
	"os"
	"testing"
)

func TestOwnerClosesBetweenNetlinkAndProcScan(t *testing.T) {
	t.Parallel()

	ln, err := net.Listen("tcp4", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer ln.Close()
	client, err := net.Dial("tcp4", ln.Addr().String())
	if err != nil {
		t.Fatal(err)
	}
	defer client.Close()
	peer, err := ln.Accept()
	if err != nil {
		t.Fatal(err)
	}
	defer peer.Close()

	src := client.LocalAddr().(*net.TCPAddr)
	dst := client.RemoteAddr().(*net.TCPAddr)
	inode, err := findInode(tcpPort(t, src.Port), tcpPort(t, dst.Port), src.IP, dst.IP)
	if err != nil {
		t.Fatal(err)
	}
	if pid, err := findPID(inode); err != nil || int(pid) != os.Getpid() {
		t.Fatalf("open client: pid=%d err=%v, want %d", pid, err, os.Getpid())
	}

	// The proxy still has its end of the connection. Only the client
	// disappears between the two steps of findPIDByIP.
	if err := client.Close(); err != nil {
		t.Fatal(err)
	}
	if pid, err := findPID(inode); pid != 0 || !errors.Is(err, ErrNotFound) {
		t.Fatalf("closed client: pid=%d err=%v, want 0, %v", pid, err, ErrNotFound)
	}
}
