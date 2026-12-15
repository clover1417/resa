package networkrules_test

import (
	"bufio"
	"fmt"
	"net/http"
	"net/url"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/clover1417/rei/internal/networkrules"
)

// scripts/compare-matcher runs this corpus against both revisions. No URL
// is fetched; only the two decision fields are written to the comparison file.
func TestDecisionCorpus(t *testing.T) {
	t.Parallel()
	output := os.Getenv("DECISION_OUTPUT")
	if output == "" {
		t.Skip("run scripts/compare-matcher with a list cache")
	}
	files, err := filepath.Glob(filepath.Join(os.Getenv("FILTER_CACHE"), "*.cache.txt"))
	if err != nil || len(files) == 0 {
		t.Fatalf("cache files: %v (%v)", files, err)
	}
	nr := networkrules.New()
	var samples []string
	seen := map[string]bool{}
	for _, file := range files {
		f, err := os.Open(file)
		if err != nil {
			t.Fatal(err)
		}
		scanner := bufio.NewScanner(f)
		scanner.Buffer(nil, 1<<20)
		for scanner.Scan() {
			line := strings.TrimSpace(scanner.Text())
			if line == "" || strings.ContainsAny(line[:1], "!#[") || strings.Contains(line, "##") || strings.Contains(line, "#%#") || seen[line] {
				continue
			}
			seen[line] = true
			if _, err := nr.ParseRule(line, nil); err != nil {
				continue
			}
			pattern, _, _ := strings.Cut(line, "$")
			pattern = strings.TrimPrefix(strings.TrimPrefix(pattern, "0.0.0.0 "), "127.0.0.1 ")
			pattern = strings.TrimSuffix(strings.TrimPrefix(pattern, "||"), "^")
			if strings.Contains(pattern, ".") && !strings.ContainsAny(pattern, " |@*^#") {
				samples = append(samples, pattern)
			}
		}
		if err := scanner.Err(); err != nil {
			t.Fatal(err)
		}
		f.Close()
	}
	for _, r := range []string{"||ads.guardian.test^", "@@||allowed.ads.guardian.test^", "0.0.0.0 hosts.guardian.test", "mail.guardian.test$image", "||files.guardian.test/path^$all", "||clean.guardian.test^$removeparam=track", "||clean.guardian.test^$removeparam=ref", "@@||keep.clean.guardian.test^$removeparam=ref"} {
		if _, err := nr.ParseRule(r, nil); err != nil {
			t.Fatal(err)
		}
	}
	nr.Compact()
	f, err := os.Create(output)
	if err != nil {
		t.Fatal(err)
	}
	defer f.Close()
	w := bufio.NewWriter(f)
	fixed := []string{"ads.guardian.test", "allowed.ads.guardian.test", "hosts.guardian.test", "mail.guardian.test", "files.guardian.test/path", "clean.guardian.test", "keep.clean.guardian.test", "example.test"}
	var blocks, redirects int
	var duration time.Duration
	const total = 100000
	for i := range total {
		sample := samples[i*7919%len(samples)]
		switch i % 10 {
		case 0, 1, 2:
			sample = fixed[(i/10)%len(fixed)]
		case 3:
			sample = "static." + sample
		case 4:
			sample = "example.test/path/" + sample
		case 5:
			sample = "example.test/?next=" + sample
		case 6:
			sample += ".invalid"
		case 7:
			sample += "-extra"
		case 8:
			sample += ":8080"
		}
		u, err := url.Parse("https://" + sample + "/?track=a&ref=b&ok=1")
		if err != nil {
			u = &url.URL{Scheme: "https", Host: "example.test", Path: "/" + sample}
		}
		req := &http.Request{Method: "GET", URL: u, Header: make(http.Header)}
		req.Header.Set("Sec-Fetch-Dest", []string{"script", "image", "document", "empty"}[(i/7)%4])
		req.Header.Set("Referer", "https://site.example/")
		if i%3 == 0 {
			req.Header.Set("Sec-Fetch-User", "?1")
			req.Header.Set("Sec-Fetch-Mode", "navigate")
		}
		if i%11 == 0 {
			req.Method = "POST"
		}
		start := time.Now()
		_, blocked, to := nr.ModifyReq(req)
		duration += time.Since(start)
		if blocked {
			blocks++
		}
		if to != "" {
			redirects++
		}
		fmt.Fprintln(w, blocked, to)
	}
	if err := w.Flush(); err != nil {
		t.Fatal(err)
	}
	if blocks == 0 || redirects == 0 {
		t.Fatal("missing decision class")
	}
	t.Logf("%d requests: %d blocks, %d redirects, %d ns/match", total, blocks, redirects, duration.Nanoseconds()/total)
}
