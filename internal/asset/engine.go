package asset

import (
	"bytes"
	"errors"
	"fmt"
	"net/http"
	"strings"

	"github.com/clover1417/resa/internal/asset/cosmetic"
	"github.com/clover1417/resa/internal/asset/cssrule"
	"github.com/clover1417/resa/internal/asset/extendedcss"
	"github.com/clover1417/resa/internal/asset/jsrule"
	"github.com/clover1417/resa/internal/asset/scriptlet"
	"github.com/clover1417/resa/internal/csp"
	"github.com/clover1417/resa/internal/httprewrite"
	"github.com/clover1417/resa/internal/networkrules"
)

const (
	specificPrefix  = "/specific"
	cosmeticCSSPath = "/cosmetic.css"
	cssRulePath     = "/cssrule.css"
	scriptletsPath  = "/scriptlets.js"
	extendedCSSPath = "/extendedcss.js"
	jsRulePath      = "/jsrule.js"
)

// Engine handles rule ingestion, HTML injection, and asset resolution.
type Engine struct {
	scriptlets  *scriptlet.Injector
	cosmetic    *cosmetic.Injector
	cssRules    *cssrule.Injector
	jsRules     *jsrule.Injector
	extendedCSS *extendedcss.Injector

	baseURL    string
	exceptions *networkrules.CosmeticExceptions
}

// NewEngine constructs an Engine with default bundles and stores. host is the
// hostname the injected asset URLs point at; the caller must configure the
// proxy to answer for the same name, or every asset load ends in a dial that
// cannot resolve.
func NewEngine(host string) (*Engine, error) {
	if host == "" {
		return nil, errors.New("host must be set")
	}
	scriptlets, err := scriptlet.NewInjectorWithDefaults()
	if err != nil {
		return nil, fmt.Errorf("create scriptlets injector: %w", err)
	}
	extendedCSS, err := extendedcss.NewInjectorWithDefaults()
	if err != nil {
		return nil, fmt.Errorf("create extended css injector: %w", err)
	}
	base := "https://" + host

	return &Engine{
		scriptlets:  scriptlets,
		cosmetic:    cosmetic.NewInjector(),
		cssRules:    cssrule.NewInjector(),
		jsRules:     jsrule.NewInjector(),
		extendedCSS: extendedCSS,

		baseURL:    base,
		exceptions: networkrules.NewCosmeticExceptions(),
	}, nil
}

// AddRule attempts to add a non-network rule. Returns handled=true if consumed.
func (e *Engine) AddRule(rule string, filterListTrusted bool) (handled bool, err error) {
	if strings.HasPrefix(rule, "@@") {
		return e.exceptions.AddRule(rule)
	}
	// Every marker handled below contains '#', and most lines are network
	// rules without one. Rejecting those here skips four or five regexes per
	// line, which took most of the time spent building the default lists.
	if !strings.Contains(rule, "#") {
		return false, nil
	}

	switch {
	case scriptlet.RuleRegex.MatchString(rule):
		if err := e.scriptlets.AddRule(rule, filterListTrusted); err != nil {
			return true, fmt.Errorf("add scriptlet: %w", err)
		}
		return true, nil
	case cosmetic.IsRule(rule):
		if err := e.cosmetic.AddRule(rule); err != nil {
			return true, fmt.Errorf("add cosmetic rule: %w", err)
		}
		return true, nil
	case extendedcss.IsRule(rule):
		if err := e.extendedCSS.AddRule(rule); err != nil {
			return true, fmt.Errorf("add extended css rule: %w", err)
		}
		return true, nil
	case filterListTrusted && cssrule.RuleRegex.MatchString(rule):
		if err := e.cssRules.AddRule(rule); err != nil {
			return true, fmt.Errorf("add css rule: %w", err)
		}
		return true, nil
	case filterListTrusted && jsrule.RuleRegex.MatchString(rule):
		if err := e.jsRules.AddRule(rule); err != nil {
			return true, fmt.Errorf("add js rule: %w", err)
		}
		return true, nil
	default:
		return false, nil
	}
}

// Inject appends asset tags for the matching hostname into HTML responses.
func (e *Engine) Inject(req *http.Request, res *http.Response) error {
	operations := []csp.PatchOperation{
		{Kind: csp.Script, ResourceURL: e.baseURL + scriptletsPath},
		{Kind: csp.Script, ResourceURL: e.baseURL + jsRulePath},
	}

	// Cross-origin referrers normally omit the path. Select the stylesheet
	// here, without sending the document URL to the asset endpoint.
	exception := e.exceptions.Match(req.URL)
	if exception != networkrules.ElemHide {
		cssBase := e.baseURL
		if exception == networkrules.GenericHide {
			cssBase += specificPrefix
		}
		operations = append(operations,
			csp.PatchOperation{Kind: csp.Script, ResourceURL: e.baseURL + extendedCSSPath},
			csp.PatchOperation{Kind: csp.Style, ResourceURL: cssBase + cosmeticCSSPath},
			csp.PatchOperation{Kind: csp.Style, ResourceURL: cssBase + cssRulePath},
		)
	}

	var injection bytes.Buffer
	for i := range operations {
		op := &operations[i]
		op.Nonce = csp.NewNonce()
		if op.Kind == csp.Script {
			injection.WriteString(scriptTag(op.ResourceURL, op.Nonce))
		} else {
			injection.WriteString(styleTag(op.ResourceURL, op.Nonce))
		}
	}
	if err := csp.PatchHeadersBatch(res, operations); err != nil {
		return fmt.Errorf("patch CSP headers: %w", err)
	}

	if err := httprewrite.AppendHTMLHeadContents(res, injection.Bytes()); err != nil {
		return fmt.Errorf("append head contents: %w", err)
	}

	return nil
}

// assetBytes returns the asset content for a hostname and asset path.
func (e *Engine) assetBytes(hostname, path string) ([]byte, error) {
	switch path {
	case cosmeticCSSPath, specificPrefix + cosmeticCSSPath:
		return e.cosmetic.GetAsset(hostname, path != cosmeticCSSPath), nil
	case cssRulePath, specificPrefix + cssRulePath:
		return e.cssRules.GetAsset(hostname, path != cssRulePath), nil
	case scriptletsPath:
		body, err := e.scriptlets.GetAsset(hostname)
		if err != nil {
			return nil, fmt.Errorf("scriptlets asset: %w", err)
		}
		return body, nil
	case extendedCSSPath:
		body, err := e.extendedCSS.GetAsset(hostname)
		if err != nil {
			return nil, fmt.Errorf("extended CSS asset: %w", err)
		}
		return body, nil
	case jsRulePath:
		body, err := e.jsRules.GetAsset(hostname)
		if err != nil {
			return nil, fmt.Errorf("js rules: %w", err)
		}
		return body, nil
	default:
		return nil, fmt.Errorf("unknown asset path: %q", path)
	}
}

func scriptTag(src, nonce string) string {
	return fmt.Sprintf(`<script nonce="%s" src="%s"></script>`, nonce, src)
}

func styleTag(href, nonce string) string {
	return fmt.Sprintf(`<link rel="stylesheet" nonce="%s" href="%s">`, nonce, href)
}
