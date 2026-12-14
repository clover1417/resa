package removejsconstant

import (
	"bytes"
	"testing"
)

func TestPruneBesideSpread(t *testing.T) {
	t.Parallel()
	got, err := stripKeys([]byte("var cfg = {...more, ad: 1};"), [][]string{{"cfg", "ad"}})
	if err != nil || !bytes.Contains(got, []byte("...more")) || bytes.Contains(got, []byte("ad:")) {
		t.Fatalf("got %q, %v", got, err)
	}
}
