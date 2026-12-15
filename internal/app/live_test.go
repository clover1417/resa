package app

import (
	"context"
	"net/http"
	"net/http/httptest"
	"runtime"
	"testing"
	"weak"

	"github.com/clover1417/resa/internal/asset"
	"github.com/clover1417/resa/internal/constants"
	"github.com/clover1417/resa/internal/filter"
	"github.com/clover1417/resa/internal/filter/whitelistserver"
	"github.com/clover1417/resa/internal/filterliststore"
	"github.com/clover1417/resa/internal/networkrules"
	"github.com/clover1417/resa/internal/process"
)

func TestRecentActivityBounded(t *testing.T) {
	t.Parallel()
	a := activity{changed: func() {}}
	req := httptest.NewRequest(http.MethodGet, "http://example.test/", nil)
	first := a.begin(req, process.Info{})
	for range historySize {
		a.begin(req, process.Info{})
	}
	if before := a.snapshot(); len(before) != historySize || before[historySize-1].ID != 2 {
		t.Fatalf("history before late response = %d rows, want last 200 requests", len(before))
	}
	late := req.WithContext(context.WithValue(req.Context(), requestKey{}, &requestState{event: first}))
	a.record(late, filterEventModify, "", "", nil)
	got := a.snapshot()
	if len(got) != historySize+1 || got[0].ID != historySize+1 || got[0].Kind != "allow" || got[historySize].ID != 1 || got[historySize].Kind != filterEventModify {
		t.Fatalf("history has %d rows, want latest %d in reverse order with no late overwrite", len(got), historySize)
	}
}

func TestActionsDoNotHideAllowedRequests(t *testing.T) {
	t.Parallel()
	a := activity{changed: func() {}}
	req := httptest.NewRequest(http.MethodGet, "http://example.test/", nil)
	for range historySize + 1 {
		e := a.begin(req, process.Info{})
		a.record(req.WithContext(context.WithValue(req.Context(), requestKey{}, &requestState{event: e})), filterEventBlock, "", "", nil)
	}
	for range 5 {
		a.begin(req, process.Info{})
	}
	rows := a.snapshot()
	if len(rows) != historySize+5 || rows[0].Kind != "allow" || rows[4].Kind != "allow" || rows[5].Kind != filterEventBlock {
		t.Fatalf("got %d rows, newest %s; want 5 allows above %d blocks", len(rows), rows[0].Kind, historySize)
	}
}

func TestAllowedTrafficDoesNotEvictActions(t *testing.T) {
	t.Parallel()
	a := activity{changed: func() {}}
	req := httptest.NewRequest(http.MethodGet, "http://example.test/", nil)
	for _, kind := range []filterEventKind{filterEventBlock, filterEventModify, filterEventRedirect} {
		first := a.begin(req, process.Info{})
		r := req.WithContext(context.WithValue(req.Context(), requestKey{}, &requestState{event: first}))
		a.record(r, kind, "", "", nil)
	}
	for range historySize * 3 {
		a.begin(req, process.Info{})
	}
	rows := a.snapshot()
	if len(rows) != historySize+3 {
		t.Fatalf("got %d rows, want %d", len(rows), historySize+3)
	}
	for i, want := range []filterEventKind{filterEventBlock, filterEventModify, filterEventRedirect} {
		if got := rows[historySize+2-i].Kind; got != want {
			t.Errorf("request %d: got %s, want %s", i+1, got, want)
		}
	}
	if a.blocked != 1 || a.seen != historySize*3+3 {
		t.Fatalf("blocked=%d seen=%d", a.blocked, a.seen)
	}
}

func TestActionHistoryWrapsOncePerRequest(t *testing.T) {
	t.Parallel()
	a := activity{changed: func() {}}
	req := httptest.NewRequest(http.MethodGet, "http://example.test/", nil)
	for range historySize + 1 {
		e := a.begin(req, process.Info{})
		r := req.WithContext(context.WithValue(req.Context(), requestKey{}, &requestState{event: e}))
		a.record(r, filterEventModify, "", "", nil)
		a.record(r, filterEventBlock, "", "", nil)
		a.begin(req, process.Info{})
	}
	rows := a.snapshot()
	blocks := 0
	for _, r := range rows {
		if r.Kind == filterEventBlock {
			blocks++
		}
	}
	if blocks != historySize || len(rows) != historySize*3/2 || rows[len(rows)-1].ID != 3 {
		t.Fatalf("got %d rows with %d blocks, want one entry per acted-on request, newest 200 only", len(rows), blocks)
	}
}

func TestSealedFilterRejectsLateSessionExceptions(t *testing.T) {
	t.Parallel()
	l := &liveFilter{activity: &activity{changed: func() {}}}
	l.publish(testGeneration(t, l))
	if !l.seal() {
		t.Fatal("clean filter was discarded")
	}
	if _, err := l.ParseRule("@@||example.test^", nil); err == nil {
		t.Fatal("old listener modified a sealed filter")
	}
}

func TestFilterGenerationPinnedPerRequest(t *testing.T) {
	t.Parallel()
	l := &liveFilter{activity: &activity{changed: func() {}}}
	before := testGeneration(t, l)
	l.publish(before)
	req := httptest.NewRequest("GET", "http://example.test/", nil)
	if _, err := l.HandleRequest(req, process.Info{}); err != nil {
		t.Fatal(err)
	}
	if _, err := l.ParseRule("@@||example.test^", nil); err != nil {
		t.Fatal(err)
	}
	after := testGeneration(t, l)
	if _, err := after.rules.ParseRule("||example.test^", nil); err != nil {
		t.Fatal(err)
	}
	if _, ok, _ := after.rules.ModifyReq(req); !ok {
		t.Fatal("fixture did not block request")
	}
	l.publish(after)
	if state := req.Context().Value(requestKey{}).(*requestState); state.generation != before {
		t.Fatal("request changed generation")
	}
	if _, block, _ := l.current.Load().rules.ModifyReq(req); block {
		t.Fatal("lost session exception")
	}
}

func TestOpenRequestsDoNotKeepReplacedFilter(t *testing.T) {
	t.Parallel()
	l := &liveFilter{activity: &activity{changed: func() {}}}
	old := testGeneration(t, l)
	l.publish(old)
	replaced := weak.Make(old)
	old = nil

	download := httptest.NewRequest(http.MethodGet, "http://example.test/file", nil)
	socket := httptest.NewRequest(http.MethodGet, "http://example.test/socket", nil)
	for _, r := range []*http.Request{download, socket} {
		if _, err := l.HandleRequest(r, process.Info{}); err != nil {
			t.Fatal(err)
		}
	}
	res := &http.Response{StatusCode: 200, Header: http.Header{}, Body: http.NoBody, Request: download}
	if err := l.HandleResponse(download, res, process.Info{}); err != nil {
		t.Fatal(err)
	}
	l.Release(socket)

	l.publish(testGeneration(t, l))
	runtime.GC()
	if replaced.Value() != nil {
		t.Fatal("open requests keep the replaced filter in memory")
	}
	runtime.KeepAlive(download)
	runtime.KeepAlive(socket)
}

func testGeneration(t *testing.T, l *liveFilter) *generation {
	t.Helper()
	nr := networkrules.New()
	assets, err := asset.NewEngine(constants.LocalEndpointHost)
	if err != nil {
		t.Fatal(err)
	}
	store, err := filterliststore.New(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	f, err := filter.NewFilter(nr, assets, store, l.activity, whitelistserver.New(l))
	if err != nil {
		t.Fatal(err)
	}
	f.Finalize()
	return &generation{f, nr, asset.NewHandler(assets)}
}

func TestOverviewIncludesRecentActionsAfterWrap(t *testing.T) {
	t.Parallel()
	a := activity{changed: func() {}}
	if got := len(a.latest(30)); got != 0 {
		t.Fatalf("empty overview has %d rows", got)
	}
	req := httptest.NewRequest(http.MethodGet, "http://example.test/", nil)
	for range historySize + 4 {
		a.begin(req, process.Info{})
	}
	e := a.begin(req, process.Info{})
	r := req.WithContext(context.WithValue(req.Context(), requestKey{}, &requestState{event: e}))
	a.record(r, filterEventBlock, "", "", nil)
	rows := a.latest(30)
	if len(rows) != 30 || rows[0].Kind != filterEventBlock || rows[29].ID != e.ID-29 {
		t.Fatal("overview did not retain the last 30 requests in reverse arrival order")
	}
	if got := len(a.latest(1000)); got != historySize {
		t.Fatalf("overview has %d rows, want %d", got, historySize)
	}
}
