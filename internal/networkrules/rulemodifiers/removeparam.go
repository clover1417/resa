package rulemodifiers

import (
	"errors"
	"fmt"
	"net/url"
	"regexp"
	"regexp/syntax"
	"strings"
	"unicode"
)

type removeparamKind int8

const (
	removeparamKindGeneric removeparamKind = iota
	removeparamKindRegexp
	removeparamKindRegexpInverse
	removeparamKindExact
	removeparamKindExactInverse
)

type RemoveParamModifier struct {
	kind   removeparamKind
	param  string
	regexp *regexp.Regexp
}

var _ QueryModifier = (*RemoveParamModifier)(nil)

func (rm *RemoveParamModifier) Parse(modifier string) error {
	if modifier == "removeparam" {
		rm.kind = removeparamKindGeneric
		return nil
	}

	eqIndex := strings.IndexByte(modifier, '=')
	if eqIndex == -1 || eqIndex == len(modifier)-1 {
		return errors.New("invalid syntax")
	}
	value := modifier[eqIndex+1:]

	var inverse bool
	if value[0] == '~' {
		inverse = true
		value = value[1:]
	}

	regexp, err := parseRegexp(value)
	if err != nil {
		return fmt.Errorf("parse regexp: %w", err)
	}
	if regexp != nil {
		if inverse {
			rm.kind = removeparamKindRegexpInverse
		} else {
			rm.kind = removeparamKindRegexp
		}
		rm.regexp = regexp
		return nil
	}

	if inverse {
		rm.kind = removeparamKindExactInverse
		rm.param = value
	} else {
		rm.kind = removeparamKindExact
		rm.param = value
	}
	return nil
}

func (rm *RemoveParamModifier) ModifyQuery(query url.Values) bool {
	if len(query) == 0 {
		return false
	}

	var modified bool
	switch rm.kind {
	case removeparamKindGeneric:
		clear(query)
		modified = true
	case removeparamKindRegexp:
		for param, values := range query {
			filtered := values[:0]
			for _, v := range values {
				// Regexp rules match the entire query parameter, not just the name.
				if rm.regexp.MatchString(param + "=" + v) {
					modified = true
				} else {
					filtered = append(filtered, v)
				}
			}
			if len(filtered) != len(values) {
				query[param] = filtered
			}
		}
	case removeparamKindRegexpInverse:
		for param, values := range query {
			filtered := values[:0]
			for _, v := range values {
				// Regexp rules match the entire query parameter, not just the name.
				if !rm.regexp.MatchString(param + "=" + v) {
					modified = true
				} else {
					filtered = append(filtered, v)
				}
			}
			if len(filtered) != len(values) {
				query[param] = filtered
			}
		}
	case removeparamKindExact:
		if _, ok := query[rm.param]; ok {
			query.Del(rm.param)
			modified = true
		}
	case removeparamKindExactInverse:
		for param := range query {
			if param != rm.param {
				query.Del(param)
				modified = true
			}
		}
	}

	return modified
}

func (rm *RemoveParamModifier) MayModify(query url.Values) bool {
	if rm.kind == removeparamKindExact {
		_, ok := query[rm.param]
		return ok
	}
	return len(query) > 0
}

func (rm *RemoveParamModifier) Cancels(modifier Modifier) bool {
	other, ok := modifier.(*RemoveParamModifier)
	if !ok {
		return false
	}

	if other.kind != rm.kind || other.param != rm.param {
		return false
	}

	if rm.regexp == nil && other.regexp == nil {
		return true
	}
	if rm.regexp == nil || other.regexp == nil {
		return false
	}
	return rm.regexp.String() == other.regexp.String()
}

// ExactName reports the query key that must be present for an exact deletion.
func (rm *RemoveParamModifier) ExactName() (string, bool) {
	return rm.param, rm.kind == removeparamKindExact
}

// RequiredInitials returns possible first runes of name=value for an anchored
// positive expression. Use the parsed regexp so alternation, flags and optional
// prefixes cannot turn a guess about the first character into a dropped rule.
func (rm *RemoveParamModifier) RequiredInitials() []rune {
	if rm.kind != removeparamKindRegexp {
		return nil
	}
	expr, err := syntax.Parse(rm.regexp.String(), syntax.Perl)
	if err != nil || expr.Op != syntax.OpConcat || len(expr.Sub) < 2 || expr.Sub[0].Op != syntax.OpBeginText {
		return nil
	}
	head := expr.Sub[1]
	if head.Op != syntax.OpLiteral || len(head.Rune) == 0 {
		return nil
	}
	first := head.Rune[0]
	chars := []rune{first}
	if head.Flags&syntax.FoldCase != 0 {
		for r := unicode.SimpleFold(first); r != first; r = unicode.SimpleFold(r) {
			chars = append(chars, r)
		}
	}
	return chars
}
