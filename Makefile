.PHONY: all core ui test ui-shots install
VERSION ?= $(shell git describe --always --dirty 2>/dev/null || echo local)
PREFIX ?= $(HOME)/.local
ENGINE ?= go
CORE_TAGS = prod

ifeq ($(ENGINE),rust)
  CORE_TAGS += rustmatcher
  TEST_TAGS = -tags rustmatcher -count=1
  MATCHER = matcher
else ifneq ($(ENGINE),go)
  $(error ENGINE must be go or rust)
endif
all: core ui

.PHONY: matcher
matcher:
	CARGO_TARGET_DIR="$(CURDIR)/build/matcher" cargo build --locked --release --manifest-path matcher/Cargo.toml

core: $(MATCHER)
	go build -tags "$(CORE_TAGS)" -ldflags "-s -w -X github.com/clover1417/rei/internal/config.Version=$(VERSION)" -o build/bin/rei-core ./cmd/rei-core

ui:
	cmake -S ui -B build/ui -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_RUNTIME_OUTPUT_DIRECTORY="$(CURDIR)/build/bin"
	cmake --build build/ui

test: all
	$(if $(MATCHER),CARGO_TARGET_DIR="$(CURDIR)/build/matcher" cargo test --locked --manifest-path matcher/Cargo.toml)
	scripts/isolated go test $(TEST_TAGS) ./...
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
