package networkrules

import (
	"encoding/binary"
	"math"
	"slices"
	"strings"

	"github.com/clover1417/resa/internal/networkrules/rule"
	"github.com/clover1417/resa/internal/ruletree"
)

// A literal is either an unanchored substring or exactly ||literal^.
// Keep the raw bytes once, sharing all other rule fields across a list.
type literal struct {
	offset       uint32
	length, kind uint16
	// One-based index of the longest preceding prefix, including duplicates.
	parent uint32
}

type literalKind struct {
	prototype  rule.Rule
	lead, tail int
}

type literalIndex struct {
	native   frozenLiterals
	text     strings.Builder
	kinds    []literalKind
	ids      map[literalKind]uint16
	entries  []literal
	starts   []int
	heads    map[uint32]uint32
	prefixes []uint64
}

func (l *literalIndex) add(pattern string, r rule.Rule) bool {
	if l.native.ready() || l.starts != nil || len(pattern) < 4 || len(r.RawRule) > math.MaxUint16 ||
		uint64(l.text.Len())+uint64(len(r.RawRule)) > math.MaxUint32 {
		return false
	}
	suffix := r.RawRule[len(pattern):]
	if suffix != "" && suffix != "$all" && suffix != "$image" {
		return false
	}
	k := literalKind{prototype: r, tail: len(suffix)}
	if strings.HasPrefix(pattern, "||") && strings.HasSuffix(pattern, "^") {
		pattern = pattern[2 : len(pattern)-1]
		k.lead = 2
		k.tail++
	} else if pattern[0] == '/' && pattern[len(pattern)-1] == '/' {
		return false
	}
	if len(pattern) < 4 || strings.ContainsAny(pattern, "|*^") {
		return false
	}
	k.prototype.RawRule = ""
	if l.ids == nil {
		l.ids = make(map[literalKind]uint16)
		l.heads = make(map[uint32]uint32)
	}
	id, ok := l.ids[k]
	if !ok {
		if len(l.kinds) > math.MaxUint16 {
			return false
		}
		id = uint16(len(l.kinds))
		l.ids[k] = id
		l.kinds = append(l.kinds, k)
	}
	prefix := binary.LittleEndian.Uint32([]byte(pattern[:4]))
	l.entries = append(l.entries, literal{parent: l.heads[prefix], offset: uint32(l.text.Len()), length: uint16(len(r.RawRule)), kind: id})
	l.heads[prefix] = uint32(len(l.entries))
	l.text.WriteString(r.RawRule)
	return true
}

func (l *literalIndex) raw(e literal) string {
	return l.text.String()[int(e.offset) : int(e.offset)+int(e.length)]
}

func (l *literalIndex) key(e literal) string {
	k := l.kinds[e.kind]
	return l.raw(e)[k.lead : int(e.length)-k.tail]
}

func bucket(s string) int { return int(s[0])<<8 | int(s[1]) }

func (l *literalIndex) compact() {
	if len(l.entries) == 0 || l.starts != nil || l.native.ready() {
		return
	}
	l.ids = nil
	if l.native.build(l) {
		l.heads = nil
		return
	}
	l.prefixes = make([]uint64, 1<<14)
	for prefix := range l.heads {
		h := prefix * 2654435761 >> 12
		l.prefixes[h>>6] |= 1 << (h & 63)
	}
	l.heads = nil
	slices.SortFunc(l.entries, func(a, b literal) int { return strings.Compare(l.key(a), l.key(b)) })
	l.starts = make([]int, 1<<16+1)
	for i, e := range l.entries {
		key := l.key(e)
		l.starts[bucket(key)+1]++
		j := uint32(i)
		for j != 0 && !strings.HasPrefix(key, l.key(l.entries[j-1])) {
			j = l.entries[j-1].parent
		}
		l.entries[i].parent = j
	}
	for i := 1; i < len(l.starts); i++ {
		l.starts[i] += l.starts[i-1]
	}
}

// The largest key <= s may be a sibling of a match. All matching keys
// are on its parent chain, since strings with a common prefix are adjacent.
func (l *literalIndex) match(url string, keep func(*rule.Rule) bool, out []*rule.Rule) []*rule.Rule {
	if len(l.entries) == 0 {
		return out
	}
	if l.native.ready() {
		for _, i := range l.native.matches(l, url) {
			e := l.entries[i]
			r := l.kinds[e.kind].prototype
			r.RawRule = l.raw(e)
			if keep(&r) {
				out = append(out, &r)
			}
		}
		return out
	}
	var seen []uint32
	ruletree.VisitStarts(url, func(s string, plain, domain bool) {
		if len(s) < 4 {
			return
		}
		prefix := binary.LittleEndian.Uint32([]byte(s[:4]))
		var first, end int
		if l.starts == nil {
			end = int(l.heads[prefix])
		} else {
			h := prefix * 2654435761 >> 12
			if l.prefixes[h>>6]&(1<<(h&63)) == 0 {
				return
			}
			b := bucket(s)
			first, end = l.starts[b], l.starts[b+1]
			for lo := first; lo < end; {
				mid := lo + (end-lo)/2
				if l.key(l.entries[mid]) <= s {
					lo = mid + 1
				} else {
					end = mid
				}
			}
		}
		for j := uint32(end); j > uint32(first); {
			i := j - 1
			e := l.entries[i]
			j = e.parent

			k := l.kinds[e.kind]
			if (k.lead == 0 && !plain) || (k.lead != 0 && !domain) {
				continue
			}
			key := l.key(e)
			if !strings.HasPrefix(s, key) || (k.lead != 0 && len(s) > len(key) && !ruletree.IsSeparator(s[len(key)])) || slices.Contains(seen, i) {
				continue
			}
			seen = append(seen, i)
			r := k.prototype
			r.RawRule = l.raw(e)
			if keep(&r) {
				out = append(out, &r)
			}
		}
	})
	return out
}

type primaryStore struct {
	*ruleStore[*rule.Rule]
	literals literalIndex
	params   paramIndex
}

func (s *primaryStore) Match(url string, keep func(*rule.Rule) bool) []*rule.Rule {
	s.mu.RLock()
	defer s.mu.RUnlock()
	return s.literals.match(url, keep, s.matchLocked(url, keep))
}

func (s *primaryStore) Compact() {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.params.build(s.generic)
	s.literals.compact()
	s.compactLocked()
}
