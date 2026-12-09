#!/usr/bin/env bash
# Builds a universal macOS binary, publishes it as a GitHub release of
# i/scattershot, and points the i/tap Homebrew formula at it.
#
# Usage: tools/release.sh 0.2.0
#
# Needs: a clean main in sync with origin, the aarch64 and x86_64 Apple
# targets for the pinned toolchain, `gh` logged in with access to both repos,
# and the signing identity below (keychain and password files are outside the
# repo; see docs/RELEASING.md).
set -euo pipefail

version="${1:?usage: tools/release.sh <version>}"
tag="v${version}"
repo="i/scattershot"
tap="i/homebrew-tap"
root="$(git rev-parse --show-toplevel)"
cd "$root"

if [[ -n "$(git status --porcelain)" ]]; then
  echo "release: the working tree is not clean" >&2
  exit 1
fi
git fetch -q origin main
if [[ "$(git rev-parse HEAD)" != "$(git rev-parse origin/main)" ]]; then
  echo "release: HEAD is not origin/main" >&2
  exit 1
fi
if git rev-parse -q --verify "refs/tags/${tag}" >/dev/null; then
  echo "release: ${tag} already exists" >&2
  exit 1
fi

# One certificate signs every release, so macOS keeps Screen Recording
# permission across upgrades: an ad-hoc signature changes with every build,
# and the permission is tied to it.
identity="${SCATTERSHOT_SIGNING_IDENTITY:-Scattershot Code Signing}"
signing_dir="${SCATTERSHOT_SIGNING_DIR:-$HOME/.config/scattershot/signing}"
keychain="$HOME/Library/Keychains/scattershot-signing.keychain-db"
security unlock-keychain -p "$(cat "$signing_dir/keychain.password")" "$keychain"
if ! security find-identity -v -p codesigning | grep -qF "\"${identity}\""; then
  echo "release: no valid code signing identity \"${identity}\"" >&2
  exit 1
fi

current="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)"
if [[ "$current" != "$version" ]]; then
  sed -i '' "s/^version = \"${current}\"$/version = \"${version}\"/" Cargo.toml
  cargo update -w -q
  git commit -q -am "Release ${tag}"
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
for target in aarch64-apple-darwin x86_64-apple-darwin; do
  cargo build -q --release --locked -p scattershot --target "$target"
done
lipo -create -output "$work/scattershot" \
  target/aarch64-apple-darwin/release/scattershot \
  target/x86_64-apple-darwin/release/scattershot
codesign --force --sign "$identity" --identifier sh.scattershot "$work/scattershot"
codesign --verify "$work/scattershot"
if ! codesign -d -r- "$work/scattershot" 2>&1 | grep -q 'certificate leaf'; then
  echo "release: the binary is not signed with a certificate" >&2
  exit 1
fi

archive="scattershot-${version}-macos.tar.gz"
tar -C "$work" -czf "$work/$archive" scattershot
sha="$(shasum -a 256 "$work/$archive" | cut -d' ' -f1)"

git tag -a "$tag" -m "Scattershot ${tag}"
git push -q origin main "$tag"
gh release create "$tag" "$work/$archive" --repo "$repo" --title "Scattershot ${tag}" \
  --notes "Universal macOS binary (Apple silicon and Intel). Install with \`brew install i/tap/scattershot\`."
asset_id="$(gh api "repos/${repo}/releases/tags/${tag}" --jq ".assets[] | select(.name == \"${archive}\") | .id")"

gh repo clone "$tap" "$work/tap" -- -q
formula="$work/tap/Formula/scattershot.rb"
cat > "$formula" <<EOF
class Scattershot < Formula
  desc "Screenshot annotator that turns UI touch-ups into instructions for coding agents"
  homepage "https://github.com/${repo}"
  # The repository is private, so the release asset is fetched through the
  # GitHub API with the installing user's token.
  url "https://api.github.com/repos/${repo}/releases/assets/${asset_id}",
      headers: [
        "Accept: application/octet-stream",
        "Authorization: Bearer #{ENV.fetch("HOMEBREW_GITHUB_API_TOKEN", "")}",
      ]
  version "${version}"
  sha256 "${sha}"

  head do
    url "ssh://git@github.com/${repo}.git", branch: "main", using: :git
    depends_on "rust" => :build
  end

  depends_on :macos

  def install
    if build.head?
      system "cargo", "install", *std_cargo_args(path: "crates/app")
    else
      bin.install "scattershot"
    end

    (buildpath/"config.toml").write Utils.safe_popen_read(bin/"scattershot", "config", "--template")
    (etc/"scattershot").install "config.toml"
  end

  def caveats
    <<~EOS
      Your settings are in #{etc}/scattershot/config.toml. Run "scattershot config" to edit them.
    EOS
  end

  service do
    run [opt_bin/"scattershot", "daemon"]
    keep_alive true
    log_path var/"log/scattershot.log"
    error_log_path var/"log/scattershot.log"
  end

  test do
    assert_match "daemon", shell_output("#{bin}/scattershot --help")
  end
end
EOF
git -C "$work/tap" commit -q -am "scattershot ${version}"
git -C "$work/tap" push -q

echo "released ${tag}: ${archive} (${sha})"
