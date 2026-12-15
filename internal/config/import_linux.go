package config

import (
	"encoding/json"
	"fmt"
	"io"
	"os"
	"path/filepath"

	"github.com/clover1417/resa/internal/autostart"
)

// ImportProfile runs under the core's instance lock. Publish config.json last:
// a crash midway can be retried, but later launches (including after a CA
// removal) must never restore files from the previous installation.
func ImportProfile() error {
	target := filepath.Join(ConfigDir, "config.json")
	if _, err := os.Lstat(target); !os.IsNotExist(err) {
		return err
	}
	old := filepath.Join(filepath.Dir(ConfigDir), "zen")
	source := filepath.Join(old, "config.json")
	data, err := os.ReadFile(source)
	if os.IsNotExist(err) {
		return autostart.ImportLauncher()
	}
	if err != nil {
		return fmt.Errorf("read old settings: %w", err)
	}
	var previous Config
	if err := json.Unmarshal(data, &previous); err != nil {
		return fmt.Errorf("parse %s: %w", source, err)
	}

	certs := filepath.Join(filepath.Dir(DataDir), "zen", "certs")
	for _, name := range []string{"rootCA.pem", "rootCA-key.pem"} {
		err := copyProfileFile(filepath.Join(certs, name), filepath.Join(DataDir, "certs", name))
		if err != nil && (previous.Certmanager.CAInstalled || !os.IsNotExist(err)) {
			return fmt.Errorf("import CA: %w", err)
		}
	}
	cache, err := GetCacheDir()
	if err != nil {
		return err
	}
	oldCache := filepath.Join(filepath.Dir(filepath.Dir(cache)), "zen", "filters")
	files, err := os.ReadDir(oldCache)
	if err != nil && !os.IsNotExist(err) {
		return fmt.Errorf("read filter cache: %w", err)
	}
	for _, file := range files {
		if file.Type().IsRegular() {
			if err := copyProfileFile(filepath.Join(oldCache, file.Name()), filepath.Join(cache, file.Name())); err != nil && !os.IsNotExist(err) {
				return fmt.Errorf("import filter cache: %w", err)
			}
		}
	}

	// A standalone config export has no migration ledger. Replaying every
	// historical migration would add lists the user has already removed.
	err = copyProfileFile(filepath.Join(old, appliedMigrationsFile), filepath.Join(ConfigDir, appliedMigrationsFile))
	if os.IsNotExist(err) {
		err = copyProfileFile(filepath.Join(old, "last_migration"), filepath.Join(ConfigDir, "last_migration"))
		if os.IsNotExist(err) {
			err = writeAppliedMigrations(len(migrations))
		}
	}
	if err != nil {
		return fmt.Errorf("import migration history: %w", err)
	}
	if err := autostart.ImportLauncher(); err != nil {
		return err
	}
	return copyProfileFile(source, target)
}

func copyProfileFile(src, dst string) error {
	f, err := os.Open(src)
	if err != nil {
		return err
	}
	defer f.Close()
	if _, err := os.Lstat(dst); !os.IsNotExist(err) {
		return err
	}
	dir := filepath.Dir(dst)
	if err := os.MkdirAll(dir, 0700); err != nil {
		return err
	}
	tmp, err := os.CreateTemp(dir, ".import-*")
	if err != nil {
		return err
	}
	defer os.Remove(tmp.Name())
	_, err = io.Copy(tmp, f)
	closeErr := tmp.Close()
	if err != nil {
		return err
	}
	if closeErr != nil {
		return closeErr
	}
	return os.Rename(tmp.Name(), dst)
}
