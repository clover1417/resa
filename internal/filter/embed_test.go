package filter

import (
	"io"
	"net/http/httptest"
	"regexp"
	"strings"
	"testing"

	"github.com/clover1417/resa/internal/asset"
	"github.com/clover1417/resa/internal/filterliststore"
	"github.com/clover1417/resa/internal/networkrules"
	"github.com/clover1417/resa/internal/process"
)

func TestDocumentHidingExceptions(t *testing.T) {
	t.Parallel()

	engine, err := asset.NewEngine("resa.test")
	if err != nil {
		t.Fatal(err)
	}
	f, err := NewFilter(networkrules.New(), engine, &fakeStore{}, fakeObserver{}, fakeWhitelist{})
	if err != nil {
		t.Fatal(err)
	}
	const rules = `##.sample-content
#$#.demo {visibility:hidden}
codepen.io,other.test,example.org###pen-ad
codepen.io###keep
codepen.io#@##keep
codepen.io,other.test,example.org#$#.ad-slot {height:0}
@@||codepen.io^$generichide
@@||other.test/embed/$generichide
@@||other.test/embed/private/$elemhide
@@||example.org^$generichide,badfilter
@@||example.org^$generichide
@@||unrelated.test^$generichide,unknown
||codepen.io/ad-frame^$subdocument`
	if err := f.AddReader(strings.NewReader(rules), "test", true); err != nil {
		t.Fatal(err)
	}
	f.Finalize()
	handler := asset.NewHandler(engine)
	links := regexp.MustCompile(`href="(https://resa\.test/[^"]+)"`)
	tests := []struct {
		name, target                           string
		wantGeneric, wantSpecific, wantBlocked bool
	}{
		{"codepen", "codepen.io:443/web-dot-dev/embed/WNRemxN?height=300", false, true, false},
		{"nested frame", "preview.codepen.io/result", false, true, false},
		{"path exception", "other.test/embed/lesson", false, true, false},
		{"outside path", "other.test/story", true, true, false},
		{"all hiding disabled", "other.test/embed/private/sample", false, false, false},
		{"disabled exception", "example.org/embed", true, true, false},
		{"unsupported condition", "unrelated.test/embed", true, false, false},
		{"similar domain", "codepen.io.example.net/embed", true, false, false},
		{"explicit ad frame", "codepen.io/ad-frame", false, false, true},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			t.Parallel()
			req := httptest.NewRequest("GET", "https://"+tt.target, nil)
			req.Header.Set("Sec-Fetch-Dest", "iframe")
			req.Header.Set("Sec-Fetch-Mode", "navigate")
			req.Header.Set("Referer", "https://web.dev/")
			block, err := f.HandleRequest(req, process.Info{})
			if err != nil {
				t.Fatal(err)
			}
			if (block != nil) != tt.wantBlocked {
				t.Fatalf("blocked = %t, want %t", block != nil, tt.wantBlocked)
			}
			if block != nil {
				if block.Body != nil {
					block.Body.Close()
				}
				return
			}
			page := httptest.NewRecorder()
			page.Header().Set("Content-Type", "text/html")
			page.WriteString("<html><head></head><body class=demo>lesson</body></html>")
			res := page.Result()
			res.Request = req
			if err := f.HandleResponse(req, res, process.Info{}); err != nil {
				t.Fatal(err)
			}
			defer res.Body.Close()
			body, err := io.ReadAll(res.Body)
			if err != nil {
				t.Fatal(err)
			}
			html := string(body)
			if !strings.Contains(html, "/scriptlets.js") || !strings.Contains(html, ">lesson</body>") {
				t.Fatalf("lost page or scriptlets: %s", html)
			}
			var css string
			for _, link := range links.FindAllStringSubmatch(html, -1) {
				load := httptest.NewRequest("GET", link[1], nil)
				load.Header.Set("Referer", "https://"+req.URL.Host+"/")
				rec := httptest.NewRecorder()
				handler.ServeHTTP(rec, load)
				css += rec.Body.String()
			}
			for marker, want := range map[string]bool{
				".sample-content": tt.wantGeneric, "visibility:hidden": tt.wantGeneric,
				"#pen-ad": tt.wantSpecific, ".ad-slot": tt.wantSpecific, "#keep": false,
			} {
				if got := strings.Contains(css, marker); got != want {
					t.Errorf("stylesheet %q contains %q = %t, want %t", css, marker, got, want)
				}
			}
		})
	}
}

func TestSubscriptionsNeedMoreThanPlayerSizeToHideAnEmbed(t *testing.T) {
	t.Parallel()
	const source = "https://example.org/list"
	const size = `##iframe[width="728"][height="90"]`
	const rules = size + "\n" + `##iframe[width="100%"][height="120"]:not([src*="player.example"], [src*="radio.example"])
##embed[height='60'][width='468']
##object[width="300"]
##video
##audio[height = "90"]
##iframe[src^="https://ads.example/"]
##video.ad-break
##iframe[height="90"][id^="ad-"]
news.example##iframe[width="728"][height="90"]
##.ad-container`
	store := &fakeStore{entries: map[string]listEntry{source: {content: rules}}}
	f, _ := newTestFilter(t, store)
	injector := &recordingInjector{}
	f.injector = injector
	if outcome := f.AddURL(t.Context(), source, "test", true, filterliststore.ModePreferCache); outcome.Err != nil {
		t.Fatal(outcome.Err)
	}
	if err := f.AddReader(strings.NewReader(size), "user", true); err != nil {
		t.Fatal(err)
	}
	var got []string
	for _, r := range injector.got() {
		got = append(got, r.rule)
	}
	assertRules(t, got, size, `##iframe[src^="https://ads.example/"]`, "##video.ad-break",
		`##iframe[height="90"][id^="ad-"]`, "news.example"+size, "##.ad-container")
}

func TestMediaAndTrackingOnTheSameSite(t *testing.T) {
	t.Parallel()
	const rules = `@@||player.example^$generichide
||player.example/ads/$subdocument
||player.example/preroll/$media
||player.example/pixel^$image
||tracker.example^
||malware.example^$all`
	engine, err := asset.NewEngine("resa.test")
	if err != nil {
		t.Fatal(err)
	}
	f, err := NewFilter(networkrules.New(), engine, &fakeStore{}, fakeObserver{}, fakeWhitelist{})
	if err != nil {
		t.Fatal(err)
	}
	if err := f.AddReader(strings.NewReader(rules), "test", true); err != nil {
		t.Fatal(err)
	}
	f.Finalize()
	tests := []struct {
		name, target, dest string
		wantBlocked        bool
	}{
		{"video player", "player.example/embed/demo", "iframe", false},
		{"audio", "player.example/episode", "audio", false},
		{"video", "player.example/film", "video", false},
		{"native stream", "player.example/live", "", false},
		{"ad inside player", "player.example/ads/frame", "iframe", true},
		{"video ad", "player.example/preroll/clip", "video", true},
		{"tracking pixel", "player.example/pixel", "image", true},
		{"tracking frame", "tracker.example/embed/demo", "iframe", true},
		{"malicious download", "malware.example/movie", "video", true},
		{"native tracker", "tracker.example/report", "", true},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			t.Parallel()
			req := httptest.NewRequest("GET", "https://"+tt.target, nil)
			if tt.dest != "" {
				req.Header.Set("Sec-Fetch-Dest", tt.dest)
				req.Header.Set("Sec-Fetch-Site", "cross-site")
			}
			block, err := f.HandleRequest(req, process.Info{})
			if err != nil {
				t.Fatal(err)
			}
			if got := block != nil; got != tt.wantBlocked {
				t.Errorf("blocked = %t, want %t", got, tt.wantBlocked)
			}
		})
	}
}
