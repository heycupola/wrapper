ZOLA ?= zola
ZOLA_VERSION := 0.23.6
ZOLA_LINUX_SHA256 := 8f5132b3522412d04e395e0b25f6d68613ad272a873e54a2b3ebf664873024a4
INSTALLER := ../cli/scripts/install.sh

.PHONY: build build-linux serve

build:
	$(ZOLA) build
	cp $(INSTALLER) public/install
	cp $(INSTALLER) public/install.sh

# For x86_64 Linux builders without a preinstalled Zola (CI and Vercel).
build-linux:
	@set -eu; tmp=$$(mktemp -d); trap 'rm -rf "$$tmp"' EXIT; \
	curl -fsSL --retry 3 --proto '=https' -o "$$tmp/zola.tar.gz" \
		https://github.com/getzola/zola/releases/download/v$(ZOLA_VERSION)/zola-v$(ZOLA_VERSION)-x86_64-unknown-linux-gnu.tar.gz; \
	echo "$(ZOLA_LINUX_SHA256)  $$tmp/zola.tar.gz" | sha256sum -c -; \
	tar -xzf "$$tmp/zola.tar.gz" -C "$$tmp" zola; \
	$(MAKE) build ZOLA="$$tmp/zola"

serve:
	$(ZOLA) serve --interface 127.0.0.1
