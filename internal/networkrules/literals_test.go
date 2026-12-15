package networkrules

import (
	"slices"
	"strings"
	"testing"

	"github.com/clover1417/resa/internal/networkrules/rule"
)

// Keep the trie as a reference for the literal index, including duplicate
// keys, parent prefixes, separator semantics and paths after the hostname.
func TestLiteralsMatchRuleStore(t *testing.T) {
	t.Parallel()
	var index literalIndex
	reference := newRuleStore[*rule.Rule]()
	patterns := []string{
		"adbox", "adbox.net", "adbox.net/00", "adbox.net/abc", "adbox.net/ab",
		"||adbox.net^", "||adbox.net/abc^", "||adbox.net^", "||adbox.net/path^",
		"adbox.net/abc$image", "||adbox.net^$all", "||abac.test^",
	}
	for i, raw := range patterns {
		r := rule.Rule{RawRule: raw, FilterName: &patterns[i]}
		pattern, _, _ := strings.Cut(raw, "$")
		if !index.add(pattern, r) {
			t.Fatalf("index rejected %q", raw)
		}
		if err := reference.Insert(pattern, &r); err != nil {
			t.Fatal(err)
		}
	}
	urls := []string{
		"https://adbox.net", "https://adbox.net/abc?adbox.net", "https://adbox.net/abcdef",
		"https://cdn.adbox.net/path?x", "https://adbox.net/path.", "https://x.adbox.net.invalid/",
		"https://notadbox.net/", "https://example.org/?next=adbox.net/path",
		"https://example.org/adbox/adbox.net/adbox.net/abc", "https://abac.test/",
	}
	keep := func(*rule.Rule) bool { return true }
	names := func(rs []*rule.Rule) []string {
		var out []string
		for _, r := range rs {
			if r.FilterName == nil || *r.FilterName != r.RawRule {
				t.Fatalf("lost rule metadata: %+v", r)
			}
			out = append(out, r.RawRule)
		}
		slices.Sort(out)
		return out
	}
	for _, compact := range []bool{false, true} {
		if compact {
			reference.Compact()
			index.compact()
		}
		for _, u := range urls {
			got := names(index.match(u, keep, nil))
			want := names(reference.Match(u, keep))
			if !slices.Equal(got, want) {
				t.Errorf("compact=%t, %s: got %v, want %v", compact, u, got, want)
			}
		}
	}
}
