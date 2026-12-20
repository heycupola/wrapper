# typed: false
# frozen_string_literal: true

# Wrapper Classic, frozen at v0.2.4 under its original MIT license.
# The update-homebrew-tap workflow copies this file to Formula/wrapper@0.2.rb
# and refuses to overwrite a different copy. Never bump or regenerate it.
class WrapperAT02 < Formula
  desc "Deprecated Classic CLI to host and attach terminal sessions across devices"
  homepage "https://github.com/heycupola/wrapper/releases/tag/v0.2.4"
  version "0.2.4"
  license "MIT"

  # Stay unlinked even when the main tap formula isn't installed yet.
  keg_only "Classic and the local-first CLI both install an executable named wrapper"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/heycupola/wrapper/releases/download/v0.2.4/wrapper-darwin-arm64.tar.gz"
      sha256 "7e56c3438e49354b54fd8ea6874e58b2bc75c2524bd56e0ce0a196f9bd065180"
    else
      url "https://github.com/heycupola/wrapper/releases/download/v0.2.4/wrapper-darwin-x86_64.tar.gz"
      sha256 "6fd546d7f9482bf85d8d2f993cd9f445c936abbda2c28dac3d90773da60b92fc"
    end
  end

  on_linux do
    if Hardware::CPU.arm?
      url "https://github.com/heycupola/wrapper/releases/download/v0.2.4/wrapper-linux-arm64.tar.gz"
      sha256 "f1475913d74f01856f6a43b6ce84a0a398c6bed4f70e0957f427b4d34f144c29"
    else
      url "https://github.com/heycupola/wrapper/releases/download/v0.2.4/wrapper-linux-x86_64.tar.gz"
      sha256 "c1c6a767c6d14a3485f35668ddc24f97682b36cff2cad15152a10ac3024f306b"
    end
  end

  def install
    # Homebrew flattens a single top-level directory, so `bin/` archives
    # stage as `wrapper` + helper at the root.
    cd "bin" if File.exist?("bin/wrapper")
    bin.install "wrapper"
    helpers = Dir["wrapper-pty-helper-*"]
    odie "missing wrapper-pty-helper binary" if helpers.empty?
    bin.install helpers
    # The released arm64 binary carries an invalid ad-hoc signature, which
    # Apple Silicon kills at launch.
    system "/usr/bin/codesign", "--force", "--sign", "-", bin/"wrapper" if OS.mac? && Hardware::CPU.arm?
  end

  def caveats
    <<~EOS
      Wrapper Classic is deprecated, frozen at v0.2.4 and gets no updates.
      It keeps its original MIT license.

      This formula is keg-only. Run Classic by its full path, because
      `wrapper` on your PATH may be another copy, such as the local-first CLI:
        #{opt_bin}/wrapper

      Classic has no QR code pairing. It signs in with `wrapper auth login`
      to a hosted account service and connects through a hosted relay.
      Nobody promises that these services stay available.

      See https://docs.wrapper.sh/guides/classic.html
    EOS
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/wrapper --version")
  end
end
