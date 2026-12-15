.PHONY: all core ui test ui-shots install
VERSION ?= $(shell git describe --always --dirty 2>/dev/null || echo local)
PREFIX ?= $(HOME)/.local
all: core ui

core:
	go build -tags prod -ldflags "-s -w -X github.com/clover1417/rei/internal/config.Version=$(VERSION)" -o build/bin/rei-core ./cmd/rei-core

ui:
	cmake -S ui -B build/ui -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_RUNTIME_OUTPUT_DIRECTORY="$(CURDIR)/build/bin"
	cmake --build build/ui

test: all
	scripts/isolated go test ./...
	scripts/isolated python3 tests/e2e.py
	scripts/isolated python3 tests/e2e.py migration zen
	scripts/isolated python3 tests/e2e.py migration zen-qt
	scripts/isolated build/bin/rei-ui-test --no-tray
	scripts/isolated build/bin/rei-ui-test --bad-config
	scripts/isolated build/bin/rei-ui-test

ui-shots: ui
	scripts/isolated build/bin/rei-ui-test --shots "$(CURDIR)/build/shots"

install: all
	install -Dm755 build/bin/rei-core "$(PREFIX)/bin/rei-core"
	install -Dm755 build/bin/rei "$(PREFIX)/bin/rei"
	install -Dm644 assets/rei/app.svg "$(PREFIX)/share/icons/hicolor/scalable/apps/rei.svg"
	install -d "$(PREFIX)/share/applications"
	sed 's|@BINDIR@|$(PREFIX)/bin|g' ui/rei.desktop.in > "$(PREFIX)/share/applications/rei.desktop"
