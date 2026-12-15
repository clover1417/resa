//go:build rustmatcher && cgo && linux

package networkrules

/*
#cgo LDFLAGS: ${SRCDIR}/../../build/matcher/release/libresa_matcher.a -ldl -lpthread -lm
#cgo noescape resa_compile
#cgo nocallback resa_compile
#cgo noescape resa_match
#cgo nocallback resa_match
#cgo noescape resa_freeze_literals
#cgo nocallback resa_freeze_literals
#cgo noescape resa_literals
#cgo nocallback resa_literals
#include <stdint.h>
#include <stddef.h>
typedef struct { uint32_t offset, length, id, seed; } entry;
void resa_compile(const uint8_t*, size_t, entry*, size_t, uint32_t*, size_t);
size_t resa_match(const uint8_t*, size_t, const entry*, size_t, const uint32_t*, size_t,
                 const uint8_t*, size_t, uint32_t*, size_t);
typedef struct { uint32_t offset; uint16_t length, kind; uint32_t parent; } literal_row;
typedef struct { uint16_t lead,tail; } bounds;
void resa_freeze_literals(const uint8_t*,size_t,const bounds*,size_t,literal_row*,size_t,uint32_t*,size_t);
size_t resa_literals(const uint8_t*,size_t,const bounds*,size_t,const literal_row*,size_t,const uint32_t*,size_t,
                    const uint8_t*,size_t,uint32_t*,size_t);
*/
import "C"

import (
	"math"
	"strings"
	"sync"
	"unsafe"

	"github.com/clover1417/resa/internal/ruletree"
)

// Contiguous, pointer-free buffers let one lookup cross the C boundary once.
// No native handles survive a call, even during concurrent filter refreshes.
type maskIndex struct {
	records []C.entry
	starts  []C.uint32_t
}

func (m *maskIndex) add(off, length, id uint32) {
	m.records = append(m.records, C.entry{offset: C.uint32_t(off), length: C.uint32_t(length), id: C.uint32_t(id)})
}

func (m *maskIndex) build(text string) {
	if len(m.records) == 0 {
		return
	}
	n := 1
	for n < len(m.records) {
		n *= 2
	}
	m.starts = make([]C.uint32_t, n+1)
	C.resa_compile(bytesOf(text), C.size_t(len(text)), &m.records[0], C.size_t(len(m.records)), &m.starts[0], C.size_t(len(m.starts)))
}

func bytesOf(s string) *C.uint8_t { return (*C.uint8_t)(unsafe.Pointer(unsafe.StringData(s))) }

func (m *maskIndex) get(text, url string, buf []uint32) []uint32 {
	if len(m.records) == 0 || len(url) < 4 {
		return nil
	}
	for {
		n := int(C.resa_match(bytesOf(text), C.size_t(len(text)), &m.records[0], C.size_t(len(m.records)), &m.starts[0], C.size_t(len(m.starts)), bytesOf(url), C.size_t(len(url)), (*C.uint32_t)(unsafe.Pointer(&buf[0])), C.size_t(len(buf))))
		if n <= len(buf) {
			return buf[:n]
		}
		buf = make([]uint32, min(n, len(m.records)))
	}
}

type frozenLiterals struct {
	starts []C.uint32_t
	bounds []C.bounds
}

func (m *frozenLiterals) ready() bool { return m.starts != nil }

func (m *frozenLiterals) build(l *literalIndex) bool {
	m.bounds = make([]C.bounds, len(l.kinds))
	for i, k := range l.kinds {
		m.bounds[i] = C.bounds{lead: C.uint16_t(k.lead), tail: C.uint16_t(k.tail)}
	}
	n := 1
	for n < len(l.entries)/2 {
		n *= 2
	}
	m.starts = make([]C.uint32_t, n+1)
	C.resa_freeze_literals(bytesOf(l.text.String()), C.size_t(l.text.Len()), &m.bounds[0], C.size_t(len(m.bounds)),
		(*C.literal_row)(unsafe.Pointer(&l.entries[0])), C.size_t(len(l.entries)), &m.starts[0], C.size_t(len(m.starts)))
	return true
}

func (m *frozenLiterals) matches(l *literalIndex, url string) []uint32 {
	if len(url) < 4 {
		return nil
	}
	var ids [8]uint32
	buf := ids[:]
	for {
		n := int(C.resa_literals(bytesOf(l.text.String()), C.size_t(l.text.Len()), &m.bounds[0], C.size_t(len(m.bounds)),
			(*C.literal_row)(unsafe.Pointer(&l.entries[0])), C.size_t(len(l.entries)), &m.starts[0], C.size_t(len(m.starts)),
			bytesOf(url), C.size_t(len(url)), (*C.uint32_t)(unsafe.Pointer(&buf[0])), C.size_t(len(buf))))
		if n <= len(buf) {
			return buf[:n]
		}
		buf = make([]uint32, min(n, len(l.entries)))
	}
}

// Short masks, ambiguous separator runs and live edits use a mutable trie.
// Only build a second trie if a reader arrives before the index is ready.
type maskTree[T comparable] struct {
	live    *ruletree.Tree[T]
	preview *ruletree.Tree[T]
	once    sync.Once
	text    strings.Builder
	values  []T
	index   maskIndex
	frozen  bool
}

func newMaskTree[T comparable]() *maskTree[T] {
	return &maskTree[T]{}
}

func indexable(p string) bool {
	// A trailing *| has a special empty-tail case in the Go trie.
	if strings.HasSuffix(p, "*|") {
		return false
	}
	body := strings.TrimPrefix(p, "||")
	if strings.Contains(p, "|||") || strings.Contains(body, "||") {
		return false
	}
	run, longest := 0, 0
	for i := 0; i < len(p); i++ {
		switch p[i] {
		case '^':
			if i+1 < len(p) && (ruletree.IsSeparator(p[i+1]) || p[i+1] == '^' || p[i+1] == '|') {
				return false
			}
			if i > 0 && p[i-1] == '*' {
				return false
			}
			run = 0
		case '*', '|':
			run = 0
		default:
			run++
			longest = max(longest, run)
		}
	}
	return longest >= 4
}

func (t *maskTree[T]) Insert(p string, v T) {
	if t.frozen || !indexable(p) || uint64(t.text.Len())+uint64(len(p)) > math.MaxUint32 {
		if t.live == nil {
			t.live = ruletree.New[T]()
		}
		t.live.Insert(p, v)
		return
	}
	if t.preview != nil {
		t.preview.Insert(p, v)
	}
	t.index.add(uint32(t.text.Len()), uint32(len(p)), uint32(len(t.values)))
	t.text.WriteString(p)
	t.values = append(t.values, v)
}

func (t *maskTree[T]) Compact() {
	if !t.frozen {
		t.index.build(t.text.String())
		t.preview = nil
		t.frozen = true
	}
	if t.live != nil {
		t.live.Compact()
	}
}

func (t *maskTree[T]) Get(url string) []T {
	var out []T
	if t.live != nil {
		out = t.live.Get(url)
	}
	if !t.frozen {
		t.once.Do(func() {
			t.preview = ruletree.New[T]()
			text := t.text.String()
			for _, r := range t.index.records {
				t.preview.Insert(text[r.offset:r.offset+r.length], t.values[r.id])
			}
		})
		return append(out, t.preview.Get(url)...)
	}
	var local [16]uint32
	for _, i := range t.index.get(t.text.String(), url, local[:]) {
		out = append(out, t.values[i])
	}
	return out
}
