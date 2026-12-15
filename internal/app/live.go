package app

import (
	"cmp"
	"context"
	"errors"
	"net/http"
	"slices"
	"sync"
	"sync/atomic"
	"time"

	"github.com/clover1417/resa/internal/filter"
	"github.com/clover1417/resa/internal/networkrules"
	nrule "github.com/clover1417/resa/internal/networkrules/rule"
	"github.com/clover1417/resa/internal/process"
)

type generation struct {
	*filter.Filter
	rules  *networkrules.NetworkRules
	assets http.Handler
}

// Keep the listener and session exceptions across filter replacements.
type liveFilter struct {
	current    atomic.Pointer[generation]
	mu         sync.Mutex
	exceptions []string
	sealed     bool
	activity   *activity
}

func (l *liveFilter) publish(g *generation) {
	l.mu.Lock()
	defer l.mu.Unlock()
	name := "Allowlist"
	for _, r := range l.exceptions {
		g.rules.ParseRule(r, &name)
	}
	l.current.Store(g)
}

func (l *liveFilter) ParseRule(rule string, name *string) (bool, error) {
	l.mu.Lock()
	defer l.mu.Unlock()
	if l.sealed {
		return false, errors.New("allowlist closed")
	}
	ok, err := l.current.Load().rules.ParseRule(rule, name)
	if err == nil && ok {
		l.exceptions = append(l.exceptions, rule)
	}
	return ok, err
}

// A handler already dispatched by the old listener can still run after Close.
func (l *liveFilter) seal() bool {
	l.mu.Lock()
	defer l.mu.Unlock()
	l.sealed = true
	return len(l.exceptions) == 0
}

func (l *liveFilter) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	l.current.Load().assets.ServeHTTP(w, r)
}

type requestKey struct{}

type requestState struct {
	// nil once no more filter calls can follow, so that a download or socket
	// that stays open does not keep a replaced filter alive.
	*generation
	event *filterEvent
}

// A response and its CNAME lookup must see the request's generation,
// even if newer requests on this connection have already switched.
func (l *liveFilter) HandleRequest(r *http.Request, p process.Info) (*http.Response, error) {
	state := &requestState{l.current.Load(), l.activity.begin(r, p)}
	*r = *r.WithContext(context.WithValue(r.Context(), requestKey{}, state))
	return state.HandleRequest(r, p)
}

func (l *liveFilter) HandleCNAMEs(r *http.Request, names func() []string, p process.Info) *http.Response {
	return r.Context().Value(requestKey{}).(*requestState).HandleCNAMEs(r, names, p)
}

func (l *liveFilter) HandleResponse(r *http.Request, res *http.Response, p process.Info) error {
	defer l.Release(r)
	return r.Context().Value(requestKey{}).(*requestState).HandleResponse(r, res, p)
}

// Release drops the request's hold on the filter that checked it.
func (l *liveFilter) Release(r *http.Request) {
	if state, ok := r.Context().Value(requestKey{}).(*requestState); ok {
		state.generation = nil
	}
}

const historySize = 200

type activity struct {
	mu            sync.Mutex
	seen, blocked uint64
	// Actions only replace other actions. Recent allows fill unused
	// space in the snapshot. Both rings refer to the same request event.
	recent, actions [historySize]*filterEvent
	acted           uint64
	changed         func()
}

func (a *activity) begin(req *http.Request, p process.Info) *filterEvent {
	event := &filterEvent{
		Kind: "allow", Method: req.Method, URL: req.URL.String(), Referer: req.Referer(),
		Time: time.Now().UnixMilli(), Process: newProcessPayload(p),
	}
	a.mu.Lock()
	a.seen++
	event.ID = a.seen
	a.recent[event.ID%historySize] = event
	a.mu.Unlock()
	a.changed()
	return event
}

func (a *activity) record(req *http.Request, kind filterEventKind, to, cname string, rules []nrule.Rule) {
	e := req.Context().Value(requestKey{}).(*requestState).event
	payload := describeRules(rules)
	a.mu.Lock()
	if e.Kind == "allow" {
		a.actions[a.acted%historySize] = e
		a.acted++
	}
	if kind == filterEventBlock && e.Kind != filterEventBlock {
		a.blocked++
	}
	e.Kind, e.To, e.CNAME = kind, to, cname
	e.Rules = append(e.Rules, payload...)
	a.mu.Unlock()
	a.changed()
}

// The overview follows requests in arrival order. It needs neither the older
// retained actions nor a sort of the combined history on every refresh.
func (a *activity) latest(limit uint64) []filterEvent {
	a.mu.Lock()
	defer a.mu.Unlock()
	rows := make([]filterEvent, min(limit, a.seen, historySize))
	for i := range rows {
		rows[i] = *a.recent[(a.seen-uint64(i))%historySize]
	}
	return rows
}

func (a *activity) snapshot() []filterEvent {
	a.mu.Lock()
	result := make([]filterEvent, 0, 2*historySize)
	for _, e := range a.actions[:min(a.acted, historySize)] {
		result = append(result, *e)
	}
	for i := range min(a.seen, historySize) {
		if e := a.recent[(a.seen-i)%historySize]; e.Kind == "allow" {
			result = append(result, *e)
		}
	}
	a.mu.Unlock()
	slices.SortFunc(result, func(a, b filterEvent) int { return cmp.Compare(b.ID, a.ID) })
	return result
}
