package main

import (
	"fmt"
	"net"
	"os"
	"path/filepath"

	"github.com/Microsoft/go-winio"
	"github.com/clover1417/rei/internal/config"
	"golang.org/x/sys/windows"
)

func lockInstance() (*os.File, error) {
	f, err := os.OpenFile(filepath.Join(config.DataDir, "rei-core.lock"), os.O_CREATE|os.O_RDWR, 0600)
	if err != nil {
		return nil, fmt.Errorf("open core lock: %w", err)
	}
	if err := windows.LockFileEx(windows.Handle(f.Fd()), windows.LOCKFILE_EXCLUSIVE_LOCK|windows.LOCKFILE_FAIL_IMMEDIATELY, 0, 1, 0, &windows.Overlapped{}); err != nil {
		f.Close()
		return nil, fmt.Errorf("lock rei-core instance: %w", err)
	}
	return f, nil
}

func listen() (net.Listener, error) {
	user, err := windows.GetCurrentProcessToken().GetTokenUser()
	if err != nil {
		return nil, fmt.Errorf("read current user SID: %w", err)
	}
	sid := user.User.Sid.String()
	return winio.ListenPipe(`\\.\pipe\rei-core-`+sid, &winio.PipeConfig{
		SecurityDescriptor: "D:P(A;;GA;;;" + sid + ")",
		InputBufferSize:    65536, OutputBufferSize: 65536,
	})
}
