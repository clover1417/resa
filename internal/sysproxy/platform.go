//go:build windows || darwin

package sysproxy

import "errors"

// Apply uses the PAC listener in the Rust core.
func Apply(url string) error {
	if err := setSystemProxy(url); err != nil {
		return errors.Join(err, clearOwned(url))
	}
	return nil
}

func Restore(url string) error {
	if url == "" {
		return Recover(true)
	}
	return clearOwned(url)
}
