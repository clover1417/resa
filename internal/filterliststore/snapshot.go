package filterliststore

import (
	"context"
	"io"
	"sync"
)

// Snapshot tracks all lists used by one build, including nested includes.
type Snapshot struct {
	store *FilterListStore
	mu    sync.Mutex
	urls  []string
}

func (st *FilterListStore) Snapshot() *Snapshot {
	return &Snapshot{store: st}
}

func (s *Snapshot) Get(ctx context.Context, url string, mode FetchMode) (io.ReadCloser, Source, error) {
	s.mu.Lock()
	s.urls = append(s.urls, url)
	s.mu.Unlock()
	return s.store.Get(ctx, url, mode)
}

// Fresh is called after all readers have completed. Opening the cached files
// checks for eviction without reading or parsing their contents again.
func (s *Snapshot) Fresh() bool {
	for _, url := range s.urls {
		r, meta, err := s.store.cache.Load(url)
		if err != nil || r == nil {
			return false
		}
		r.Close()
		if !meta.IsFresh() {
			return false
		}
	}
	return true
}
