.PHONY: all core ui test ui-shots install install-cli install-desktop matcher check-paths packages demo stage-cli stage-desktop integration unit notices
PREFIX ?= $(HOME)/.local
export BUILD_DIR ?= build
export CARGO_TARGET_DIR := $(abspath $(BUILD_DIR))/native
CARGO_FLAGS = --manifest-path core/Cargo.toml --release --locked
REGISTRY := $(or $(CARGO_HOME),$(HOME)/.cargo)
SYSROOT := $(shell rustc --print sysroot 2>/dev/null)
export RUSTFLAGS += --remap-path-prefix=$(CURDIR)=. --remap-path-prefix=$(REGISTRY)=/cargo --remap-path-prefix=$(SYSROOT)=/rust
export CFLAGS += -ffile-prefix-map=$(CURDIR)=. -ffile-prefix-map=$(REGISTRY)=/cargo

all: core ui

core:
	cargo build $(CARGO_FLAGS) --bin resa --bin resa-core
	install -Dm755 $(BUILD_DIR)/native/release/resa-core $(BUILD_DIR)/bin/resa-core
	install -Dm755 $(BUILD_DIR)/native/release/resa $(BUILD_DIR)/bin/resa

# The old hybrid is used only by the comparison harness.
matcher:
	CARGO_TARGET_DIR="$(abspath $(BUILD_DIR))/matcher" cargo build --locked --release --manifest-path matcher/Cargo.toml

ui:
	cmake -S ui -B $(BUILD_DIR)/ui -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_RUNTIME_OUTPUT_DIRECTORY="$(abspath $(BUILD_DIR))/bin"
	cmake --build $(BUILD_DIR)/ui

test: check-paths unit
	$(MAKE) integration

unit:
	cargo test $(CARGO_FLAGS)
	cargo test --locked --manifest-path matcher/Cargo.toml

integration:
	scripts/isolated python3 tests/e2e.py
	scripts/isolated python3 tests/regressions.py
	scripts/isolated python3 tests/terminal.py
	scripts/isolated python3 tests/e2e.py migration zen
	scripts/isolated python3 tests/e2e.py migration zen-qt
	scripts/isolated python3 tests/e2e.py migration rei
	scripts/isolated $(BUILD_DIR)/bin/resa-ui-test --no-tray
	scripts/isolated $(BUILD_DIR)/bin/resa-ui-test --bad-config
	scripts/isolated $(BUILD_DIR)/bin/resa-ui-test

ui-shots: ui
	scripts/isolated $(BUILD_DIR)/bin/resa-ui-test --shots "$(abspath $(BUILD_DIR))/shots"

install-cli: core
	$(MAKE) stage-cli

stage-cli:
	install -Dm755 $(BUILD_DIR)/bin/resa-core "$(DESTDIR)$(PREFIX)/bin/resa-core"
	install -Dm755 $(BUILD_DIR)/bin/resa "$(DESTDIR)$(PREFIX)/bin/resa"

install: install-cli install-desktop

install-desktop: ui
	$(MAKE) stage-desktop

stage-desktop:
	install -Dm755 $(BUILD_DIR)/bin/resa-desktop "$(DESTDIR)$(PREFIX)/bin/resa-desktop"
	install -Dm644 assets/resa/app.svg "$(DESTDIR)$(PREFIX)/share/icons/hicolor/scalable/apps/resa.svg"
	install -d "$(DESTDIR)$(PREFIX)/share/applications"
	sed 's|@BINDIR@|$(PREFIX)/bin|g' ui/resa.desktop.in > "$(DESTDIR)$(PREFIX)/share/applications/resa.desktop"

check-paths: all
	python3 scripts/check-paths.py $(BUILD_DIR)/bin/resa $(BUILD_DIR)/bin/resa-core $(BUILD_DIR)/bin/resa-desktop

notices:
	python3 scripts/notices.py $(BUILD_DIR)/notices linux

packages: check-paths notices
	python3 -B scripts/package-linux.py $(BUILD_DIR)

demo: all
	scripts/isolated python3 scripts/record-demo.py $(BUILD_DIR)
