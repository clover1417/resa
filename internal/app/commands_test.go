package app

import (
	"os"
	"path/filepath"
	"testing"

	"github.com/clover1417/resa/internal/config"
)

func TestImportCannotGrantScriptPermission(t *testing.T) {
	old := config.ConfigDir
	config.ConfigDir = t.TempDir()
	t.Cleanup(func() { config.ConfigDir = old })
	a := &App{config: &config.Config{}}
	path := filepath.Join(config.ConfigDir, "lists.json")
	data := []byte(`[{"url":"https://new.test","enabled":true,"trusted":true},
		{"url":"http://ordinary.test","trusted":true}, {"url":"https://off.test","enabled":false}]`)
	if err := os.WriteFile(path, data, 0600); err != nil {
		t.Fatal(err)
	}
	if err := a.importLists(path); err != nil {
		t.Fatal(err)
	}
	lists := a.config.GetFilterLists()
	if len(lists) != 3 || !lists[0].Enabled || lists[0].Trusted || !lists[1].Enabled || lists[1].Trusted || lists[2].Enabled {
		t.Fatalf("imported %+v", lists)
	}
	for _, allow := range []bool{true, false} {
		if err := a.config.SetFilterListTrust(lists[0].URL, allow); err != nil {
			t.Fatal(err)
		}
		if got := a.config.GetFilterLists()[0]; !got.Enabled || got.Trusted != allow {
			t.Fatalf("after trust change: %+v", got)
		}
	}
}
