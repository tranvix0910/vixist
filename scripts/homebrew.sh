#!/usr/bin/env bash
# Write Formula/vx.rb and Casks/vixist.rb for a release into a homebrew-tap checkout.
# Usage: scripts/homebrew.sh <tag> <dir with release assets> <tap dir>
set -euo pipefail

tag="$1" assets="$2" tap="$3"
version="${tag#v}"
repo="https://github.com/tranvix0910/vixist"
url="$repo/releases/download/$tag"

sha() { shasum -a 256 "$assets/$1" | cut -d' ' -f1; }

vx_arm="vx-$tag-aarch64-apple-darwin.tar.gz"
vx_x86="vx-$tag-x86_64-apple-darwin.tar.gz"
dmg="Vixist_${version}_universal.dmg"
for f in "$vx_arm" "$vx_x86" "$dmg"; do
  [ -f "$assets/$f" ] || { echo "missing release asset: $f" >&2; exit 1; }
done

mkdir -p "$tap/Formula" "$tap/Casks"

cat > "$tap/Formula/vx.rb" <<EOF
class Vx < Formula
  desc "Inspect and clean packages, caches and build artifacts"
  homepage "$repo"
  version "$version"
  license "MIT"

  if Hardware::CPU.arm?
    url "$url/$vx_arm"
    sha256 "$(sha "$vx_arm")"
  else
    url "$url/$vx_x86"
    sha256 "$(sha "$vx_x86")"
  end

  def install
    bin.install "vx"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/vx --version")
  end
end
EOF

cat > "$tap/Casks/vixist.rb" <<EOF
cask "vixist" do
  version "$version"
  sha256 "$(sha "$dmg")"

  url "$url/Vixist_#{version}_universal.dmg"
  name "Vixist"
  desc "Inspect and clean packages, caches and build artifacts"
  homepage "$repo"

  # The app updates itself through the Tauri updater.
  auto_updates true
  depends_on :macos

  app "Vixist.app"

  zap trash: [
    "~/Library/Application Support/dev.vixist.app",
    "~/Library/Application Support/vixist",
    "~/Library/Caches/dev.vixist.app",
    "~/Library/Preferences/dev.vixist.app.plist",
    "~/Library/Saved Application State/dev.vixist.app.savedState",
    "~/Library/WebKit/dev.vixist.app",
  ]

  caveats <<~CAVEATS
    Vixist is not notarized by Apple. On first launch macOS will block it:
    open System Settings > Privacy & Security and click "Open Anyway".
  CAVEATS
end
EOF

echo "Wrote Formula/vx.rb and Casks/vixist.rb for $tag"
