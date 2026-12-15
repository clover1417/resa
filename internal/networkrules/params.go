package networkrules

import (
	"net/url"
	"slices"
	"unicode/utf8"

	"github.com/clover1417/resa/internal/networkrules/rule"
	"github.com/clover1417/resa/internal/networkrules/rulemodifiers"
)

// Patternless removal rules can number in the thousands. Index their necessary
// conditions, then run the regular modifier checks on the selected rules.
// Exceptions must never use this index: they can cancel a whole multi-action rule.
type paramIndex struct {
	indexed  int
	names    map[string][]int
	initials map[rune][]int
	rest     []int
}

func (idx *paramIndex) build(rules []*rule.Rule) {
	if len(rules) == idx.indexed {
		return
	}
	if idx.names == nil {
		idx.names = make(map[string][]int)
		idx.initials = make(map[rune][]int)
	}
	for i := idx.indexed; i < len(rules); i++ {
		r := rules[i]
		if len(r.ActionModifiers()) == 0 && len(r.QueryModifiers()) == 1 {
			if m, ok := r.QueryModifiers()[0].(*rulemodifiers.RemoveParamModifier); ok {
				if key, ok := m.ExactName(); ok {
					idx.names[key] = append(idx.names[key], i)
					continue
				}
				if chars := m.RequiredInitials(); len(chars) > 0 {
					for _, ch := range chars {
						idx.initials[ch] = append(idx.initials[ch], i)
					}
					continue
				}
			}
		}
		idx.rest = append(idx.rest, i)
	}
	idx.indexed = len(rules)
}

func (idx *paramIndex) candidates(query url.Values, dst []int) []int {
	var initials [8]rune
	seen := initials[:0]
	for name := range query {
		dst = append(dst, idx.names[name]...)
		first := '='
		if name != "" {
			first, _ = utf8.DecodeRuneInString(name)
		}
		if group := idx.initials[first]; len(group) > 0 && !slices.Contains(seen, first) {
			dst = append(dst, group...)
			seen = append(seen, first)
		}
	}
	if len(dst) == 0 {
		return idx.rest
	}
	dst = append(dst, idx.rest...)
	slices.Sort(dst)
	return slices.Compact(dst)
}

func (s *primaryStore) matchRequest(text string, query url.Values, keep func(*rule.Rule) bool) []*rule.Rule {
	s.mu.RLock()
	defer s.mu.RUnlock()
	var out []*rule.Rule
	var local [64]int
	for _, i := range s.params.candidates(query, local[:0]) {
		if r := s.generic[i]; keep(r) {
			out = append(out, r)
		}
	}
	// Edits since the last Compact are live immediately.
	out = s.matchPatterns(text, keep, s.generic[s.params.indexed:], out)
	return s.literals.match(text, keep, out)
}
