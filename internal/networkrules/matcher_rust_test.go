//go:build rustmatcher && cgo && linux

package networkrules

import (
	"math/rand/v2"
	"slices"
	"strings"
	"testing"
	"unsafe"

	"github.com/clover1417/resa/internal/ruletree"
)

func TestFrozenPatterns(t *testing.T) {
	t.Parallel()
	if unsafe.Sizeof(literal{}) != 12 || unsafe.Offsetof(literal{}.parent) != 8 {
		t.Fatal("literal row layout changed")
	}
	tree := newMaskTree[int]()
	ref := ruletree.New[int]()
	patterns := []string{"a", "||foo.example^", "|https://", "||cdn.*.org^", "**video**js|", "banner*^", "||ads.example^/file", "file^image", "||ads^", "??||bad", "/asset^image", "||foo.example^|", "||a^", "||video.*", "cdn.example*foo", "||test.*.org/", "||foo^*", "|https://*.example/asset*|", "query=*email*", "*example*"}
	for range 32 {
		patterns = append(patterns, "||foo.example^")
	}
	for i, p := range patterns {
		if i == 3 && !slices.Contains(tree.Get("https://foo.example/"), 1) {
			t.Fatal("missing rule during load")
		}
		tree.Insert(p, i)
		ref.Insert(p, i)
	}
	if !slices.Contains(tree.Get("https://foo.example/"), len(patterns)-1) {
		t.Fatal("missing insertion after first lookup")
	}
	tree.Compact()
	if len(tree.index.records) < 32 {
		t.Fatal("native index was not built")
	}
	urls := []string{"", "https://foo.example", "https://cdn.test.org/", "http://ads.example/file", "https://foo.example/asset///image?query=email", "https://foo.example/asset" + strings.Repeat("/example", 300), "https://test.co.org/", "https://foo.example/asset/video.js", "http://foo.example.invalid/other"}
	check := func(url string) {
		got, want := tree.Get(url), ref.Get(url)
		slices.Sort(got)
		slices.Sort(want)
		if !slices.Equal(got, want) {
			t.Fatalf("%s: got %v, want %v", url, got, want)
		}
	}
	for _, u := range urls {
		check(u)
	}
	tree.Insert("||foo.example^", 999)
	ref.Insert("||foo.example^", 999)
	tree.Compact()
	for _, u := range urls {
		check(u)
	}
}

func TestPatternCorpus(t *testing.T) {
	t.Parallel()
	rng := rand.New(rand.NewPCG(24, 42))
	parts := []string{"video", "banner", "player", "file", "abc", "123", ".js", "_", ":", "@", "/", "?", "==", "-", "&", "/", "cdn", ".org", "%20", "$", "~", "+"}
	pick := func(options ...string) string { return options[rng.IntN(len(options))] }
	tree, ref := newMaskTree[int](), ruletree.New[int]()
	patterns := map[int]string{}
	urls := make([]string, 0, 3000)
	for n := range 3000 {
		host := pick("news.example.org", "cdn.test.com", "banner.org", "player.com")
		scheme := "https://"
		prefix := pick("||", "|", "*", "")
		var p, u strings.Builder
		p.WriteString(prefix)
		if prefix == "|" {
			p.WriteString(scheme)
		}
		u.WriteString(scheme + host + "/")
		if prefix == "||" || prefix == "|" {
			p.WriteString(host + pick("/", "^", "*/"))
		}
		for range 6 {
			part := pick(parts...)
			u.WriteString(part)
			p.WriteString(pick(part, part, part, "*", "^"))
		}
		p.WriteString(pick("|", "", "*"))
		patterns[n] = p.String()
		tree.Insert(p.String(), n)
		ref.Insert(p.String(), n)
		urls = append(urls, u.String())
	}
	tree.Compact()
	ref.Compact()
	for _, u := range urls {
		got, want := tree.Get(u), ref.Get(u)
		slices.Sort(got)
		slices.Sort(want)
		if !slices.Equal(got, want) {
			for _, id := range append(got, want...) {
				if slices.Contains(got, id) != slices.Contains(want, id) {
					t.Fatalf("url=%s mask=%s Rust=%v Go=%v", u, patterns[id], slices.Contains(got, id), slices.Contains(want, id))
				}
			}
			t.Fatalf("duplicates: %s", u)
		}
	}
}
