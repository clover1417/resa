//go:build !rustmatcher

package networkrules

import "github.com/clover1417/resa/internal/ruletree"

type maskTree[T comparable] = ruletree.Tree[T]

func newMaskTree[T comparable]() *maskTree[T] { return ruletree.New[T]() }

type frozenLiterals struct{}

func (*frozenLiterals) build(*literalIndex) bool               { return false }
func (*frozenLiterals) ready() bool                            { return false }
func (*frozenLiterals) matches(*literalIndex, string) []uint32 { return nil }
