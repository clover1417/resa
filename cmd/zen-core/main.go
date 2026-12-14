package main

import (
	"context"
	"errors"
	"flag"
	"fmt"
	"log"
	"net"
	"os"
	"os/signal"
	"path/filepath"
	"syscall"

	"github.com/irbis-sh/zen-desktop/internal/app"
	"github.com/irbis-sh/zen-desktop/internal/config"
	"github.com/irbis-sh/zen-desktop/internal/logger"
	"github.com/irbis-sh/zen-desktop/internal/sysproxy"
)

func main() {
	start := flag.Bool("start", false, "Start filtering immediately")
	uninstall := flag.Bool("uninstall-ca", false, "Remove Zen's certificate and exit")
	flag.Parse()
	if err := run(*start, *uninstall); err != nil {
		log.Print(err)
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
}

func run(start, uninstall bool) error {
	ctx, cancel := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM, syscall.SIGHUP)
	defer cancel()
	dir := os.Getenv("XDG_RUNTIME_DIR")
	if !filepath.IsAbs(dir) {
		return errors.New("set XDG_RUNTIME_DIR to a private absolute directory")
	}
	path := filepath.Join(dir, "zen-qt.sock")
	lock, err := os.OpenFile(path+".lock", os.O_CREATE|os.O_RDWR, 0600)
	if err != nil {
		return fmt.Errorf("open core lock: %w", err)
	}
	defer lock.Close()
	if err := syscall.Flock(int(lock.Fd()), syscall.LOCK_EX|syscall.LOCK_NB); err != nil {
		return fmt.Errorf("another zen-core owns the socket: %w", err)
	}

	if err := logger.SetupLogger(); err != nil {
		log.Printf("configure logging: %v", err)
	}
	c, err := config.New()
	if err != nil {
		return err
	}
	c.RunMigrations()
	s := &server{cancel: cancel, clients: make(map[*client]struct{})}
	s.app, err = app.NewApp(c, s.notify)
	if err != nil {
		return err
	}
	if uninstall {
		return s.app.UninstallCA()
	}
	if err := sysproxy.Recover(false); err != nil {
		log.Printf("check stale PAC: %v", err)
	}
	if info, err := os.Lstat(path); err == nil {
		if info.Mode()&os.ModeSocket == 0 {
			return fmt.Errorf("%s is not a socket", path)
		}
		if err := os.Remove(path); err != nil {
			return fmt.Errorf("remove stale socket: %w", err)
		}
	}
	old := syscall.Umask(0177)
	ln, err := net.Listen("unix", path)
	syscall.Umask(old)
	if err != nil {
		return fmt.Errorf("listen: %w", err)
	}
	defer ln.Close()
	if err := os.Chmod(path, 0600); err != nil {
		return fmt.Errorf("set socket mode: %w", err)
	}
	if start {
		result := s.app.StartProxy()
		go func() {
			if err := <-result; err != nil {
				log.Printf("start proxy: %v", err)
			}
		}()
	}
	go func() { <-ctx.Done(); ln.Close() }()
	for {
		conn, err := ln.Accept()
		if err != nil {
			stopErr := s.app.Shutdown()
			if ctx.Err() != nil {
				return stopErr
			}
			return errors.Join(err, stopErr)
		}
		go s.serve(conn)
	}
}
