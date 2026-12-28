# make            build
# make check      every test that needs no sound or screen
# make lint       formatting, clippy and translations
# make e2e        the sound and window tests, on a PipeWire of their own (nothing is heard)
# make install    install under $(DESTDIR)$(PREFIX)
PREFIX ?= /usr
CARGO ?= cargo
ID = io.github.SaladinSetyo.Boomlet
SHARE = $(DESTDIR)$(PREFIX)/share
BIN = target/release/boomlet
MO = $(patsubst po/%.po,target/locale/%/LC_MESSAGES/boomlet.mo,$(wildcard po/*.po))

all: $(MO)
	$(CARGO) build --release --locked

target/locale/%/LC_MESSAGES/boomlet.mo: po/%.po
	mkdir -p $(@D)
	msgfmt --check -o $@ $<

check:
	$(CARGO) test --release --locked
	desktop-file-validate data/$(ID).desktop

lint:
	$(CARGO) fmt --check
	$(CARGO) clippy --locked --all-targets -- -D warnings
	po/update.sh --check

e2e: all
	tests/e2e/all.sh $(BIN) target/e2e

install:
	install -Dm755 $(BIN) $(DESTDIR)$(PREFIX)/bin/boomlet
	ln -sf boomlet $(DESTDIR)$(PREFIX)/bin/speaker-bass
	install -Dm644 data/$(ID).desktop $(SHARE)/applications/$(ID).desktop
	install -Dm644 data/$(ID).metainfo.xml $(SHARE)/metainfo/$(ID).metainfo.xml
	install -Dm644 data/icons/hicolor/scalable/apps/$(ID).svg $(SHARE)/icons/hicolor/scalable/apps/$(ID).svg
	install -Dm644 data/icons/hicolor/symbolic/apps/$(ID)-symbolic.svg $(SHARE)/icons/hicolor/symbolic/apps/$(ID)-symbolic.svg
	install -Dm644 data/boomlet.1 $(SHARE)/man/man1/boomlet.1
	ln -sf boomlet.1 $(SHARE)/man/man1/speaker-bass.1
	for mo in $(MO); do install -Dm644 $$mo $(SHARE)/locale/$${mo#target/locale/}; done

.PHONY: all check lint e2e install
