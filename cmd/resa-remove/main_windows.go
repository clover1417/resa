// Windowed cleanup for the portable ZIP.
package main

import (
	"os"
	"os/exec"
	"path/filepath"
	"syscall"

	"golang.org/x/sys/windows"
)

func cleanup() error {
	exe, err := os.Executable()
	if err != nil {
		return err
	}
	cmd := exec.Command(filepath.Join(filepath.Dir(exe), "resa.exe"), "cleanup")
	cmd.SysProcAttr = &syscall.SysProcAttr{CreationFlags: windows.CREATE_NO_WINDOW}
	return cmd.Run()
}

func main() {
	title, _ := windows.UTF16PtrFromString("Remove Resa")
	if err := cleanup(); err != nil {
		message, _ := windows.UTF16PtrFromString("The Resa Personal CA, proxy or login settings may remain. Quit Resa and retry.")
		windows.MessageBox(0, message, title, windows.MB_ICONERROR)
		os.Exit(1)
	}
	message, _ := windows.UTF16PtrFromString("You can now delete this folder.")
	windows.MessageBox(0, message, title, windows.MB_ICONINFORMATION)
}
