.PHONY: all core ui test ui-shots install
VERSION ?= $(shell git describe --always --tags --dirty 2>/dev/null || echo qt)
PREFIX ?= $(HOME)/.local
all: core ui

core:
	go build -tags prod -ldflags "-s -w -X github.com/irbis-sh/zen-desktop/internal/config.Version=$(VERSION)" -o build/bin/zen-core ./cmd/zen-core

ui:
	cmake -S ui -B build/ui -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_RUNTIME_OUTPUT_DIRECTORY="$(CURDIR)/build/bin"
	cmake --build build/ui

test: all
	scripts/isolated go test ./...
	scripts/isolated python3 tests/e2e.py
	scripts/isolated build/bin/zen-ui-test --no-tray
	scripts/isolated build/bin/zen-ui-test --bad-config
	scripts/isolated build/bin/zen-ui-test

ui-shots: ui
	scripts/isolated build/bin/zen-ui-test --shots "$(CURDIR)/build/shots"

install: all
	install -Dm755 build/bin/zen-core "$(PREFIX)/bin/zen-core"
	install -Dm755 build/bin/zen-qt "$(PREFIX)/bin/zen-qt"
	install -Dm644 assets/logo.svg "$(PREFIX)/share/icons/hicolor/scalable/apps/zen-qt.svg"
	install -d "$(PREFIX)/share/applications"
	sed 's|@BINDIR@|$(PREFIX)/bin|g' ui/zen-qt.desktop.in > "$(PREFIX)/share/applications/zen-qt.desktop"
