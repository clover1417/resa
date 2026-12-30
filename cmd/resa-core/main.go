package main

import (
	"context"
	"errors"
	"flag"
	"fmt"
	"log"
	"os"
	"os/signal"
	"syscall"

	"github.com/clover1417/resa/internal/app"
	"github.com/clover1417/resa/internal/config"
	"github.com/clover1417/resa/internal/logger"
	"github.com/clover1417/resa/internal/sysproxy"
)

func main() {
	start := flag.Bool("start", false, "Start filtering immediately")
	uninstall := flag.Bool("uninstall-ca", false, "Remove Resa's certificate and exit")
	version := flag.Bool("version", false, "Print the version")
	flag.Parse()
	if *version {
		fmt.Println("Resa", config.Version)
		return
	}
	if err := run(*start, *uninstall); err != nil {
		log.Print(err)
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
}

func run(start, uninstall bool) error {
	ctx, cancel := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM, syscall.SIGHUP)
	defer cancel()
	lock, err := lockInstance()
	if err != nil {
		return err
	}
	defer lock.Close()

	if err := logger.SetupLogger(); err != nil {
		log.Printf("configure logging: %v", err)
	}
	if err := config.ImportProfile(); err != nil {
		return fmt.Errorf("import profile: %w", err)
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
	ln, err := listen()
	if err != nil {
		return fmt.Errorf("listen for desktop: %w", err)
	}
	defer ln.Close()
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
