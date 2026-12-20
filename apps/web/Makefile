BUN ?= bun
MDBOOK ?= mdbook
DIST ?= ../../dist
ARCHIVES := $(foreach os,darwin linux,$(foreach arch,arm64 x86_64,wrapper-$(os)-$(arch).tar.gz))
PACKAGES := $(foreach arch,arm64 x86_64,wrapper-linux-$(arch).deb wrapper-linux-$(arch).rpm)

.PHONY: install build preview serve

install:
	$(BUN) install --frozen-lockfile

build: install
	$(BUN) run build

# Opt in to local downloads and local docs only for a release rehearsal.
# A regular build never copies staged binaries into the published site.
preview:
	$(MDBOOK) build ../docs
	WRAPPER_LOCAL_PREVIEW=1 $(MAKE) build
	cp -R ../docs/book public/docs
	cargo xtask link-preview
	mkdir -p public/downloads
	cp $(addprefix $(DIST)/,$(ARCHIVES) $(PACKAGES) checksums.txt linux-packages-checksums.txt) public/downloads/
	cd public/downloads && shasum -a 256 -c checksums.txt linux-packages-checksums.txt

serve: install
	$(BUN) run dev
