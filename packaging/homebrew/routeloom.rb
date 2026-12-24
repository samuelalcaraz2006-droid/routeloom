# typed: strict
# frozen_string_literal: true

# Template Homebrew formula for RouteLoom (Apache-2.0).
# SHA-256 digests and version URLs are populated during tagged releases
# (see .github/workflows/release.yml and docs/DISTRIBUTION.md).
class Routeloom < Formula
  desc "Local-first semantic product graph, Studio, and MCP server"
  homepage "https://github.com/samuelalcaraz2006-droid/routeloom"
  version "0.2.0"
  license "Apache-2.0"

  BASE_URL = "https://github.com/samuelalcaraz2006-droid/routeloom/releases/download/v#{version}"

  on_macos do
    if Hardware::CPU.arm?
      url "#{BASE_URL}/routeloom-cli-aarch64-apple-darwin.tar.xz"
      sha256 "REPLACE_WITH_SHA256_AARCH64_APPLE_DARWIN"
    else
      url "#{BASE_URL}/routeloom-cli-x86_64-apple-darwin.tar.xz"
      sha256 "REPLACE_WITH_SHA256_X86_64_APPLE_DARWIN"
    end
  end

  on_linux do
    if Hardware::CPU.arm?
      url "#{BASE_URL}/routeloom-cli-aarch64-unknown-linux-gnu.tar.xz"
      sha256 "REPLACE_WITH_SHA256_AARCH64_LINUX_GNU"
    else
      url "#{BASE_URL}/routeloom-cli-x86_64-unknown-linux-gnu.tar.xz"
      sha256 "REPLACE_WITH_SHA256_X86_64_LINUX_GNU"
    end
  end

  def install
    bin.install "routeloom"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/routeloom --version")
  end
end
