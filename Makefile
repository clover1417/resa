.PHONY: all core ui test ui-shots install install-cli matcher
VERSION ?= $(shell git describe --always --dirty 2>/dev/null || echo local)
PREFIX ?= $(HOME)/.local
export CARGO_TARGET_DIR := $(CURDIR)/build/native
export RESA_VERSION := $(VERSION)
CARGO_FLAGS = --manifest-path core/Cargo.toml --release --locked

all: core ui

core:
	cargo build $(CARGO_FLAGS) --bin resa --bin resa-core
	install -Dm755 build/native/release/resa-core build/bin/resa-core
	install -Dm755 build/native/release/resa build/bin/resa

# The old hybrid is used only by the comparison harness.
matcher:
	CARGO_TARGET_DIR="$(CURDIR)/build/matcher" cargo build --locked --release --manifest-path matcher/Cargo.toml

ui:
	cmake -S ui -B build/ui -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_RUNTIME_OUTPUT_DIRECTORY="$(CURDIR)/build/bin"
	cmake --build build/ui

test: all
	cargo test $(CARGO_FLAGS)
	cargo test --locked --manifest-path matcher/Cargo.toml
	scripts/isolated python3 tests/e2e.py
	scripts/isolated python3 tests/regressions.py
	scripts/isolated python3 tests/terminal.py
	scripts/isolated python3 tests/e2e.py migration zen
	scripts/isolated python3 tests/e2e.py migration zen-qt
	scripts/isolated python3 tests/e2e.py migration rei
	scripts/isolated build/bin/resa-ui-test --no-tray
	scripts/isolated build/bin/resa-ui-test --bad-config
	scripts/isolated build/bin/resa-ui-test

ui-shots: ui
	scripts/isolated build/bin/resa-ui-test --shots "$(CURDIR)/build/shots"

install-cli: core
	install -Dm755 build/bin/resa-core "$(PREFIX)/bin/resa-core"
	install -Dm755 build/bin/resa "$(PREFIX)/bin/resa"

install: install-cli ui
	install -Dm755 build/bin/resa-desktop "$(PREFIX)/bin/resa-desktop"
	install -Dm644 assets/resa/app.svg "$(PREFIX)/share/icons/hicolor/scalable/apps/resa.svg"
	install -d "$(PREFIX)/share/applications"
	sed 's|@BINDIR@|$(PREFIX)/bin|g' ui/resa.desktop.in > "$(PREFIX)/share/applications/resa.desktop"
