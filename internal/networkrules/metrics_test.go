package networkrules_test

import (
	"fmt"
	"os"
	"strings"
	"testing"
)

type usage struct {
	cpu, rss, peak float64
}

func readUsage(t *testing.T) usage {
	t.Helper()
	data, err := os.ReadFile("/proc/self/status")
	if err != nil {
		t.Fatal(err)
	}
	var used usage
	for _, line := range strings.Split(string(data), "\n") {
		var value float64
		if _, err := fmt.Sscanf(line, "VmRSS: %f kB", &value); err == nil {
			used.rss = value / 1024
		}
		if _, err := fmt.Sscanf(line, "VmHWM: %f kB", &value); err == nil {
			used.peak = value / 1024
		}
	}
	if used.rss == 0 || used.peak == 0 {
		t.Fatal("missing process memory counters")
	}
	used.cpu = processTime(t)
	return used
}
