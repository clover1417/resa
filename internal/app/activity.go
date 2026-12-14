package app

import (
	"net/http"
	"strings"

	nrule "github.com/irbis-sh/zen-desktop/internal/networkrules/rule"
	"github.com/irbis-sh/zen-desktop/internal/process"
)

type filterEventKind string

const (
	filterEventBlock    filterEventKind = "block"
	filterEventRedirect filterEventKind = "redirect"
	filterEventModify   filterEventKind = "modify"
)

type rulePayload struct {
	RawRule    string `json:"rawRule"`
	FilterName string `json:"filterName"`
}

type processPayload struct {
	ID       int             `json:"id"`
	Name     string          `json:"name"`
	DiskPath string          `json:"diskPath"`
	Via      *processPayload `json:"via,omitempty"`
}

type filterEvent struct {
	ID      uint64          `json:"id"`
	Time    int64           `json:"time"`
	Kind    filterEventKind `json:"kind"`
	Method  string          `json:"method"`
	URL     string          `json:"url"`
	To      string          `json:"to,omitempty"`
	Referer string          `json:"referer,omitempty"`
	CNAME   string          `json:"cname,omitempty"` // the CNAME target a rule blocked
	Rules   []rulePayload   `json:"rules"`
	Process processPayload  `json:"process"`
}

func describeRules(rules []nrule.Rule) []rulePayload {
	payloadRules := make([]rulePayload, len(rules))
	for i, rule := range rules {
		filterName := ""
		if rule.FilterName != nil {
			filterName = *rule.FilterName
		}

		payloadRules[i] = rulePayload{
			RawRule:    strings.Clone(rule.RawRule),
			FilterName: filterName,
		}
	}

	return payloadRules
}

func newProcessPayload(info process.Info) processPayload {
	payload := processPayload{ID: int(info.PID), DiskPath: info.ExecutablePath}
	if info.PID != 0 {
		payload.Name, _ = info.Name()
	}
	if info.Via != nil {
		via := newProcessPayload(*info.Via)
		payload.Via = &via
	}
	return payload
}

func (a *activity) OnFilterBlock(req *http.Request, _ string, rules []nrule.Rule) {
	a.record(req, filterEventBlock, "", "", rules)
}

func (a *activity) OnFilterRedirect(req *http.Request, _ string, to string, rules []nrule.Rule) {
	a.record(req, filterEventRedirect, to, "", rules)
}

func (a *activity) OnFilterModify(req *http.Request, _ string, rules []nrule.Rule) {
	a.record(req, filterEventModify, "", "", rules)
}

func (a *activity) OnFilterBlockCNAME(req *http.Request, _ string, cname string, rules []nrule.Rule) {
	a.record(req, filterEventBlock, "", cname, rules)
}
