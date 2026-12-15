//go:build !linux

package networkrules_test

import "testing"

func processTime(t *testing.T) float64 {
	t.Fatal("MATCH_METRICS needs Linux process counters")
	return 0
}
