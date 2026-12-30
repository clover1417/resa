package main

import (
	"os"
	"syscall"
)

func abort() {
	// The core gave us our own process group. Include any open password prompt.
	if syscall.Getpgrp() == os.Getpid() {
		_ = syscall.Kill(-os.Getpid(), syscall.SIGKILL)
	}
	os.Exit(0)
}
