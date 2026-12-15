package networkrules

import (
	"fmt"
	"net/url"
	"strings"
	"sync"
)

type HidingException uint8

const (
	NoHidingException HidingException = iota
	GenericHide
	ElemHide
)

type hidingRule struct {
	pattern string
	kind    HidingException
}

// CosmeticExceptions never participate in network allowlisting. Their pattern
// matches the document URL, which can differ from the stylesheet's Referer.
type CosmeticExceptions struct {
	rules    *ruleStore[hidingRule]
	disabled sync.Map // hidingRule -> struct{}, independent of list load order
}

func NewCosmeticExceptions() *CosmeticExceptions {
	return &CosmeticExceptions{rules: newRuleStore[hidingRule]()}
}

func (c *CosmeticExceptions) AddRule(raw string) (bool, error) {
	body, ok := strings.CutPrefix(raw, "@@")
	if !ok {
		return false, nil
	}
	pattern, mods, ok := parseRuleParts(body)
	if !ok {
		return false, nil
	}
	flag, disabled := strings.CutSuffix(mods, ",badfilter")
	if !disabled {
		flag, disabled = strings.CutPrefix(mods, "badfilter,")
	}
	r := hidingRule{pattern: pattern}
	switch flag {
	case "generichide":
		r.kind = GenericHide
	case "elemhide":
		r.kind = ElemHide
	default:
		// Never widen an exception by ignoring a condition we don't support.
		return false, nil
	}
	if disabled {
		c.disabled.Store(r, struct{}{})
		return true, nil
	}
	if err := c.rules.Insert(pattern, r); err != nil {
		return true, fmt.Errorf("insert cosmetic exception: %w", err)
	}
	return true, nil
}

func (c *CosmeticExceptions) Match(document *url.URL) HidingException {
	matches := c.rules.Match(renderURLWithoutPort(document), func(r hidingRule) bool {
		_, disabled := c.disabled.Load(r)
		return !disabled
	})
	result := NoHidingException
	for _, r := range matches {
		result = max(result, r.kind)
	}
	return result
}
