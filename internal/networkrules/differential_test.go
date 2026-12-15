package networkrules_test

import (
	"bufio"
	"crypto/sha256"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"net/url"
	"os"
	"path/filepath"
	"runtime"
	"runtime/debug"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/clover1417/resa/internal/networkrules"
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
	loadStart := time.Now()
	nr, samples := loadMatcher(t, files)
	loadDuration := time.Since(loadStart)
	measureDecisions(t, nr, samples, output, loadDuration)
}

func loadMatcher(t *testing.T, files []string) (*networkrules.NetworkRules, []string) {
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
	if len(samples) == 0 {
		t.Fatal("no usable request samples in the filter cache")
	}
	nr.Compact()
	return nr, samples
}

// Only ModifyReq is timed. The process CPU counter also includes request
// construction and the cost of recording each answer.
func measureDecisions(t *testing.T, nr *networkrules.NetworkRules, samples []string, output string, load time.Duration) {
	f, err := os.Create(output)
	if err != nil {
		t.Fatal(err)
	}

	w := bufio.NewWriter(f)
	fixed := []string{"ads.guardian.test", "allowed.ads.guardian.test", "hosts.guardian.test", "mail.guardian.test", "files.guardian.test/path", "clean.guardian.test", "keep.clean.guardian.test", "example.test"}
	var blocks, redirects int
	var duration time.Duration
	const total = 100000
	ns := make([]int64, total)
	h := sha256.New()
	metrics := os.Getenv("MATCH_METRICS")
	var before usage
	var corpus *bufio.Writer
	if name := os.Getenv("RESA_CORPUS_OUT"); name != "" {
		dest, err := os.Create(name)
		if err != nil {
			t.Fatal(err)
		}
		defer dest.Close()
		corpus = bufio.NewWriter(dest)
		defer corpus.Flush()
	}
	var reader *bufio.Scanner
	if name := os.Getenv("RESA_CORPUS"); name != "" {
		src, err := os.Open(name)
		if err != nil {
			t.Fatal(err)
		}
		defer src.Close()
		reader = bufio.NewScanner(src)
		samples = nil
	}
	if metrics != "" {
		debug.FreeOSMemory()
		before = readUsage(t)
	}
	for i := range total {
		var req *http.Request
		if reader != nil {
			if !reader.Scan() {
				t.Fatal("incomplete corpus")
			}
			row := strings.Split(reader.Text(), "\t")
			u, err := url.Parse(row[1])
			if err != nil {
				t.Fatal(err)
			}
			req = &http.Request{Method: row[0], URL: u, Header: make(http.Header)}
			req.Header.Set("Sec-Fetch-Dest", row[2])
			req.Header.Set("Referer", row[4])
			if row[3] != "" {
				req.Header.Set("Sec-Fetch-User", row[3])
				req.Header.Set("Sec-Fetch-Mode", "navigate")
			}
		} else {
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
			req = &http.Request{Method: "GET", URL: u, Header: make(http.Header)}
			req.Header.Set("Sec-Fetch-Dest", []string{"script", "image", "document", "empty"}[(i/7)%4])
			req.Header.Set("Referer", "https://site.example/")
			if i%3 == 0 {
				req.Header.Set("Sec-Fetch-User", "?1")
				req.Header.Set("Sec-Fetch-Mode", "navigate")
			}
			if i%11 == 0 {
				req.Method = "POST"
			}
			if corpus != nil {
				fmt.Fprintln(corpus, strings.Join([]string{req.Method, req.URL.String(), req.Header.Get("Sec-Fetch-Dest"), req.Header.Get("Sec-Fetch-User"), req.Referer()}, "\t"))
				continue
			}
		}
		io.WriteString(h, req.Method+" "+req.URL.String()+" "+req.Header.Get("Sec-Fetch-Dest")+" "+req.Header.Get("Sec-Fetch-User")+" "+req.Referer()+"\n")
		start := time.Now()
		_, blocked, to := nr.ModifyReq(req)
		elapsed := time.Since(start)
		ns[i] = elapsed.Nanoseconds()
		duration += elapsed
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
	if err := f.Close(); err != nil {
		t.Fatal(err)
	}
	if metrics != "" {
		after := readUsage(t)
		runtime.KeepAlive(nr)
		slices.Sort(ns)
		result := map[string]any{
			"input_sha256": fmt.Sprintf("%x", h.Sum(nil)), "requests": total, "blocks": blocks, "redirects": redirects,
			"load_ms": float64(load) / 1e6, "cpu_seconds": after.cpu - before.cpu,
			"loaded_mib": before.rss, "end_mib": after.rss, "peak_mib": after.peak,
			"mean_us": float64(duration) / total / 1e3, "p50_us": float64(ns[total/2-1]) / 1e3,
			"p95_us": float64(ns[total*95/100-1]) / 1e3, "p99_us": float64(ns[total*99/100-1]) / 1e3,
		}
		data, err := json.Marshal(result)
		if err != nil {
			t.Fatal(err)
		}
		if err = os.WriteFile(metrics, data, 0600); err != nil {
			t.Fatal(err)
		}
	}
	if corpus != nil {
		return
	}
	if blocks == 0 || redirects == 0 {
		t.Fatal("missing decision class")
	}
	t.Logf("%d requests: %d blocks, %d redirects, %d ns/match", total, blocks, redirects, duration.Nanoseconds()/total)
}
